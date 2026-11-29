//! Home Assistant: entities, scripts, scenes and automations through the REST API.
//!
//! `GET /api/states` lists every entity with its state and attributes; it is cached briefly, so
//! typing does not ask Home Assistant on every key. The areas of the entities come from one
//! template (`POST /api/template` with `area_name()`), which needs an administrator's token;
//! without it the results simply have no area. Home Assistant answers a token without
//! administrator rights there with 401 as well: that 401 means "no areas", not a rejected token,
//! and the template is not sent again with the same token (Home Assistant may log each such
//! refusal as a failed login). Actions call services
//! (`POST /api/services/<domain>/<service>` with the entity id): toggle, turn on and off,
//! brightness, run scripts and scenes, trigger automations, change a thermostat's target, open,
//! close and stop covers, lock and unlock, start and dock vacuums. Opening a cover and unlocking
//! a lock are dangerous (a garage door, the front door); everything else is a change.
//! Status: the configured `status_entities`, pending updates (`update.*` entities that are `on`)
//! and whether the API answers; asked once per poll, without retries, while the search keeps
//! the last list (marked stale after a failed poll). Repairs are only available through the
//! WebSocket API, which Scry does not use. A token Home Assistant rejects (401 on the states, an
//! entity or a service call) is not sent again on every search ([`SignInGuard`]): with
//! `ip_ban_enabled` Home Assistant would block the computer's address.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::time::Instant;

use async_trait::async_trait;
use scry_config::integrations::HomeAssistantConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{ErrorKind, Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use url::Url;

use crate::common::{self, Cache, Credential, Ctx, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "homeassistant",
    label: "Home Assistant",
    keyword: "ha",
    icon: "home",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(10),
    actions: true,
};

/// The domains searched when the configuration names none.
pub const DEFAULT_DOMAINS: &[&str] = &[
    "light",
    "switch",
    "fan",
    "cover",
    "climate",
    "media_player",
    "scene",
    "script",
    "automation",
    "input_boolean",
    "lock",
    "vacuum",
];

/// How long the areas of the entities are used before they are asked again.
const AREA_TTL: Duration = Duration::from_secs(300);
/// How long the areas are not asked again after they could not be read.
const AREA_RETRY: Duration = Duration::from_secs(300);
/// Step of the brightness actions in percent.
const BRIGHTNESS_STEP: i64 = 10;
/// Step of the thermostat actions when the entity names none.
const TEMPERATURE_STEP: f64 = 0.5;
/// Most pending updates named in the detail of the update check.
const MAX_UPDATES_NAMED: usize = 3;

/// An entity of `/api/states`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Entity {
    pub entity_id: String,
    pub state: String,
    pub attributes: Map<String, Value>,
}

impl Entity {
    pub fn domain(&self) -> &str {
        self.entity_id
            .split_once('.')
            .map_or(self.entity_id.as_str(), |(d, _)| d)
    }

    fn object_id(&self) -> &str {
        self.entity_id.split_once('.').map_or("", |(_, o)| o)
    }

    fn attr(&self, key: &str) -> Option<&str> {
        self.attributes
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.attributes
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
    }

    /// The friendly name, else the entity id.
    pub fn name(&self) -> &str {
        self.attr("friendly_name").unwrap_or(&self.entity_id)
    }

    fn reachable(&self) -> bool {
        self.state != "unavailable"
    }

    fn is_on(&self) -> bool {
        match self.domain() {
            "media_player" => !matches!(self.state.as_str(), "off" | "standby" | "unavailable"),
            _ => self.state == "on",
        }
    }

    /// The `supported_features` bit mask (0 when missing).
    fn features(&self) -> u64 {
        self.attributes
            .get("supported_features")
            .and_then(Value::as_u64)
            .unwrap_or(0)
    }

    /// A cover without a feature list may do everything; with one, it says.
    fn cover_supports(&self, bit: u64) -> bool {
        self.attributes.get("supported_features").is_none() || self.features() & bit != 0
    }

    /// Lights that can dim: any colour mode but plain on/off.
    fn dimmable(&self) -> bool {
        if self
            .attributes
            .get("brightness")
            .is_some_and(Value::is_number)
        {
            return true;
        }
        self.attributes
            .get("supported_color_modes")
            .and_then(Value::as_array)
            .is_some_and(|m| m.iter().any(|m| m.as_str().is_some_and(|m| m != "onoff")))
    }

    /// The single target temperature of a thermostat (not a low/high range).
    fn target_temperature(&self) -> Option<f64> {
        self.number("temperature")
    }
}

/// Cover features of Home Assistant (`CoverEntityFeature`).
const COVER_OPEN: u64 = 1;
const COVER_CLOSE: u64 = 2;
const COVER_STOP: u64 = 8;

/// Additional service data of a command.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Data {
    None,
    /// `brightness_step_pct`.
    Brightness(i64),
    /// The target temperature up (+1) or down (-1) by one step.
    Temperature(i8),
}

/// A service call: the action id, the service in the entity's domain, labels, risk, the domains
/// it applies to and when it is offered.
struct Command {
    id: &'static str,
    service: &'static str,
    de: &'static str,
    en: &'static str,
    risk: Risk,
    domains: &'static [&'static str],
    data: Data,
    when: fn(&Entity) -> bool,
}

const SWITCHES: &[&str] = &["light", "switch", "fan", "input_boolean", "media_player"];

fn reachable(e: &Entity) -> bool {
    e.reachable()
}
fn off(e: &Entity) -> bool {
    e.reachable() && !e.is_on()
}
fn on(e: &Entity) -> bool {
    e.reachable() && e.is_on()
}
fn dimmable(e: &Entity) -> bool {
    e.reachable() && e.dimmable()
}
fn dimmable_on(e: &Entity) -> bool {
    on(e) && e.dimmable()
}
fn thermostat(e: &Entity) -> bool {
    e.reachable() && e.target_temperature().is_some()
}
fn cover_can_open(e: &Entity) -> bool {
    e.reachable() && e.state != "open" && e.cover_supports(COVER_OPEN)
}
fn cover_can_close(e: &Entity) -> bool {
    e.reachable() && e.state != "closed" && e.cover_supports(COVER_CLOSE)
}
fn cover_moving(e: &Entity) -> bool {
    matches!(e.state.as_str(), "opening" | "closing") && e.cover_supports(COVER_STOP)
}
fn unlocked(e: &Entity) -> bool {
    e.reachable() && e.state != "locked"
}
fn locked(e: &Entity) -> bool {
    e.state == "locked"
}
fn not_cleaning(e: &Entity) -> bool {
    e.reachable() && e.state != "cleaning"
}
fn away_from_dock(e: &Entity) -> bool {
    e.reachable() && !matches!(e.state.as_str(), "docked" | "returning")
}

const COMMANDS: &[Command] = &[
    Command {
        id: "toggle",
        service: "toggle",
        de: "Umschalten",
        en: "Toggle",
        risk: Risk::Change,
        domains: SWITCHES,
        data: Data::None,
        when: reachable,
    },
    Command {
        id: "turn_on",
        service: "turn_on",
        de: "Einschalten",
        en: "Turn on",
        risk: Risk::Change,
        domains: SWITCHES,
        data: Data::None,
        when: off,
    },
    Command {
        id: "turn_off",
        service: "turn_off",
        de: "Ausschalten",
        en: "Turn off",
        risk: Risk::Change,
        domains: SWITCHES,
        data: Data::None,
        when: on,
    },
    Command {
        id: "brightness_up",
        service: "turn_on",
        de: "Heller",
        en: "Brighter",
        risk: Risk::Change,
        domains: &["light"],
        data: Data::Brightness(BRIGHTNESS_STEP),
        when: dimmable,
    },
    Command {
        id: "brightness_down",
        service: "turn_on",
        de: "Dunkler",
        en: "Dimmer",
        risk: Risk::Change,
        domains: &["light"],
        data: Data::Brightness(-BRIGHTNESS_STEP),
        when: dimmable_on,
    },
    Command {
        id: "script.run",
        service: "turn_on",
        de: "Ausführen",
        en: "Run",
        risk: Risk::Change,
        domains: &["script"],
        data: Data::None,
        when: reachable,
    },
    Command {
        id: "scene.activate",
        service: "turn_on",
        de: "Aktivieren",
        en: "Activate",
        risk: Risk::Change,
        domains: &["scene"],
        data: Data::None,
        when: reachable,
    },
    Command {
        id: "automation.trigger",
        service: "trigger",
        de: "Auslösen",
        en: "Trigger",
        risk: Risk::Change,
        domains: &["automation"],
        data: Data::None,
        when: reachable,
    },
    Command {
        id: "automation.enable",
        service: "turn_on",
        de: "Aktivieren",
        en: "Enable",
        risk: Risk::Change,
        domains: &["automation"],
        data: Data::None,
        when: off,
    },
    Command {
        id: "automation.disable",
        service: "turn_off",
        de: "Deaktivieren",
        en: "Disable",
        risk: Risk::Change,
        domains: &["automation"],
        data: Data::None,
        when: on,
    },
    Command {
        id: "climate.warmer",
        service: "set_temperature",
        de: "Wärmer",
        en: "Warmer",
        risk: Risk::Change,
        domains: &["climate"],
        data: Data::Temperature(1),
        when: thermostat,
    },
    Command {
        id: "climate.cooler",
        service: "set_temperature",
        de: "Kühler",
        en: "Cooler",
        risk: Risk::Change,
        domains: &["climate"],
        data: Data::Temperature(-1),
        when: thermostat,
    },
    // A cover may be a garage door or a gate: opening it lets people in.
    Command {
        id: "cover.open",
        service: "open_cover",
        de: "Öffnen",
        en: "Open",
        risk: Risk::Dangerous,
        domains: &["cover"],
        data: Data::None,
        when: cover_can_open,
    },
    Command {
        id: "cover.close",
        service: "close_cover",
        de: "Schließen",
        en: "Close",
        risk: Risk::Change,
        domains: &["cover"],
        data: Data::None,
        when: cover_can_close,
    },
    Command {
        id: "cover.stop",
        service: "stop_cover",
        de: "Anhalten",
        en: "Stop",
        risk: Risk::Change,
        domains: &["cover"],
        data: Data::None,
        when: cover_moving,
    },
    Command {
        id: "lock.lock",
        service: "lock",
        de: "Abschließen",
        en: "Lock",
        risk: Risk::Change,
        domains: &["lock"],
        data: Data::None,
        when: unlocked,
    },
    Command {
        id: "lock.unlock",
        service: "unlock",
        de: "Aufschließen",
        en: "Unlock",
        risk: Risk::Dangerous,
        domains: &["lock"],
        data: Data::None,
        when: locked,
    },
    Command {
        id: "vacuum.start",
        service: "start",
        de: "Saugen starten",
        en: "Start cleaning",
        risk: Risk::Change,
        domains: &["vacuum"],
        data: Data::None,
        when: not_cleaning,
    },
    Command {
        id: "vacuum.return",
        service: "return_to_base",
        de: "Zur Station",
        en: "Return to dock",
        risk: Risk::Change,
        domains: &["vacuum"],
        data: Data::None,
        when: away_from_dock,
    },
];

/// Domains whose first action is the quick one (toggle, run), not opening Home Assistant.
const QUICK: &[&str] = &[
    "light",
    "switch",
    "fan",
    "input_boolean",
    "media_player",
    "script",
    "scene",
    "automation",
];

/// What `on` and `off` of a binary sensor mean for its health, by device class.
fn binary_sensor_health(class: &str, on: bool) -> Health {
    match (class, on) {
        // "On" means danger.
        ("safety" | "smoke" | "gas" | "carbon_monoxide" | "moisture" | "heat", true) => {
            Health::Down
        }
        // "On" means a problem that needs attention; for a lock it is unlocked, for an
        // opening it is open.
        (
            "problem" | "battery" | "tamper" | "update" | "cold" | "lock" | "door" | "garage_door"
            | "window" | "opening",
            true,
        ) => Health::Degraded,
        // "Off" means it is gone: no connection, no power, not running, not there.
        ("connectivity" | "power" | "plug" | "running" | "presence", false) => Health::Down,
        // Closed doors, no motion, quiet, and every class without a good or bad state.
        _ => Health::Ok,
    }
}

/// The health of a status entity and its state in words.
pub fn entity_health(e: &Entity, ctx: &Ctx) -> (Health, String) {
    let state = e.state.as_str();
    let text = state_text(e, ctx);
    let health = match (e.domain(), state) {
        (_, "unavailable") => Health::Down,
        (_, "unknown") => Health::Unknown,
        ("binary_sensor", s) => {
            binary_sensor_health(e.attr("device_class").unwrap_or(""), s == "on")
        }
        ("update", "on") => Health::Degraded,
        ("update", _) => Health::Ok,
        ("alarm_control_panel", "triggered") => Health::Down,
        ("lock", "jammed") => Health::Down,
        ("vacuum", "error") => Health::Down,
        // Readings have no good or bad state.
        ("sensor" | "input_number" | "input_select" | "input_text" | "number" | "select", _) => {
            Health::Ok
        }
        // A switch, an automation or a device that should run.
        (_, "off") => Health::Degraded,
        (_, "problem" | "error") => Health::Down,
        _ => Health::Ok,
    };
    (health, text)
}

/// The state in words: "an", "21,5 °C", "nicht verfügbar".
fn state_text(e: &Entity, ctx: &Ctx) -> String {
    let s = e.state.as_str();
    if e.domain() == "sensor" || e.domain() == "input_number" || e.domain() == "number" {
        return match e.attr("unit_of_measurement") {
            Some(u) => format!("{s} {u}"),
            None => s.to_owned(),
        };
    }
    let (de, en) = match s {
        "on" => ("an", "on"),
        "off" => ("aus", "off"),
        "unavailable" => ("nicht verfügbar", "unavailable"),
        "unknown" => ("unbekannt", "unknown"),
        "open" => ("offen", "open"),
        "closed" => ("geschlossen", "closed"),
        "opening" => ("öffnet", "opening"),
        "closing" => ("schließt", "closing"),
        "locked" => ("abgeschlossen", "locked"),
        "unlocked" => ("aufgeschlossen", "unlocked"),
        "jammed" => ("blockiert", "jammed"),
        "playing" => ("spielt", "playing"),
        "paused" => ("pausiert", "paused"),
        "idle" => ("bereit", "idle"),
        "standby" => ("Standby", "standby"),
        "cleaning" => ("saugt", "cleaning"),
        "docked" => ("in der Station", "docked"),
        "returning" => ("fährt zurück", "returning"),
        "heat" => ("heizen", "heat"),
        "cool" => ("kühlen", "cool"),
        "heat_cool" => ("heizen/kühlen", "heat/cool"),
        "auto" => ("automatisch", "auto"),
        "home" => ("zu Hause", "home"),
        "not_home" => ("abwesend", "away"),
        "problem" => ("Problem", "problem"),
        "error" => ("Fehler", "error"),
        _ => (s, s),
    };
    ctx.tr(de, en).to_owned()
}

fn state_tone(e: &Entity) -> Tone {
    match e.state.as_str() {
        "unavailable" | "jammed" | "error" | "problem" => Tone::Error,
        "on" | "playing" | "cleaning" | "home" | "heat" | "cool" | "heat_cool" | "auto" => Tone::Ok,
        "unlocked" | "open" | "opening" => Tone::Warning,
        _ => Tone::Neutral,
    }
}

fn domain_label(domain: &str, ctx: &Ctx) -> String {
    let (de, en) = match domain {
        "light" => ("Licht", "Light"),
        "switch" => ("Schalter", "Switch"),
        "fan" => ("Ventilator", "Fan"),
        "cover" => ("Abdeckung", "Cover"),
        "climate" => ("Thermostat", "Thermostat"),
        "media_player" => ("Mediaplayer", "Media player"),
        "scene" => ("Szene", "Scene"),
        "script" => ("Skript", "Script"),
        "automation" => ("Automatisierung", "Automation"),
        "input_boolean" => ("Schalter (Helfer)", "Toggle helper"),
        "lock" => ("Schloss", "Lock"),
        "vacuum" => ("Staubsauger", "Vacuum"),
        other => (other, other),
    };
    ctx.tr(de, en).to_owned()
}

fn domain_icon(domain: &str) -> &'static str {
    match domain {
        "light" => "light",
        "switch" | "input_boolean" | "fan" => "power",
        "media_player" => "volume",
        "scene" => "palette",
        "script" => "play",
        "automation" => "clock",
        "lock" => "lock",
        "climate" => "activity",
        _ => "home",
    }
}

/// A temperature with one decimal: "21,5 °C".
fn degrees(value: f64, unit: &str, german: bool) -> String {
    let text = format!("{value:.1} {unit}");
    if german { text.replace('.', ",") } else { text }
}

/// The new target of a thermostat: one step up or down, within its limits.
fn next_target(e: &Entity, direction: i8) -> Option<f64> {
    let current = e.target_temperature()?;
    let step = e
        .number("target_temp_step")
        .filter(|s| *s > 0.0)
        .unwrap_or(TEMPERATURE_STEP);
    let mut next = current + step * f64::from(direction);
    if let Some(min) = e.number("min_temp") {
        next = next.max(min);
    }
    if let Some(max) = e.number("max_temp") {
        next = next.min(max);
    }
    Some((next * 10.0).round() / 10.0)
}

/// A Home Assistant instance: search provider and status source.
pub struct HomeAssistant {
    cfg: HomeAssistantConfig,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Vec<Entity>>,
    areas: Cache<HashMap<String, String>>,
    /// When the areas last could not be read (they are not asked again for a while).
    areas_failed: Mutex<Option<Instant>>,
    /// The token that may not render templates (no administrator): the areas are not asked
    /// with it again.
    no_admin: Mutex<Option<SecretString>>,
    /// The token the cached areas were read with; a new one reads them again at once.
    areas_token: Mutex<Option<SecretString>>,
    /// A token Home Assistant rejected: not sent again on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for HomeAssistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HomeAssistant")
            .field("name", &self.cfg.name)
            .finish_non_exhaustive()
    }
}

impl HomeAssistant {
    pub fn new(cfg: HomeAssistantConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        Ok(Arc::new(Self {
            cfg,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            areas: Cache::new(AREA_TTL),
            areas_failed: Mutex::new(None),
            no_admin: Mutex::new(None),
            areas_token: Mutex::new(None),
            guard: SignInGuard::new(Credential::Token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The domains searched.
    fn domains(&self) -> Vec<&str> {
        if self.cfg.domains.is_empty() {
            DEFAULT_DOMAINS.to_vec()
        } else {
            self.cfg.domains.iter().map(String::as_str).collect()
        }
    }

    /// The long-lived token; `Err` with the remembered rejection while Home Assistant's last
    /// refusal of it is recent (see [`SignInGuard`]).
    async fn token(&self) -> Result<SecretString, ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("homeassistant-token", token.expose());
        self.guard.check(&token, &self.ctx)?;
        Ok(token)
    }

    /// Adds the token (`Authorization: Bearer <token>`).
    fn auth(
        &self,
        http: &Http,
        builder: RequestBuilder,
        token: &SecretString,
    ) -> Result<RequestBuilder, NetError> {
        let value = SecretString::new(format!("Bearer {}", token.expose()));
        http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            value.expose(),
        )
    }

    /// A request with the token, sent and noted: a 401 on the states, an entity or a service
    /// call is a rejected token (see [`SignInGuard::note`]). The area template does not go
    /// through here (see [`HomeAssistant::areas`]).
    async fn send_json<T: serde::de::DeserializeOwned>(
        &self,
        http: &Http,
        builder: RequestBuilder,
    ) -> Result<T, ProviderError> {
        let token = self.token().await?;
        let req = self.auth(http, builder, &token)?;
        Ok(self.guard.note(&token, http.json(req).await)?)
    }

    /// `<base>/api/<segments…>`, each segment percent-encoded.
    fn api_url(&self, segments: &[&str]) -> Result<Url, NetError> {
        let mut url = self.http.url("api")?;
        url.path_segments_mut()
            .map_err(|()| {
                NetError::Config("the Home Assistant address cannot take a path".to_owned())
            })?
            .extend(segments);
        Ok(url)
    }

    /// Every entity (cached).
    pub async fn entities(&self) -> Result<Arc<Vec<Entity>>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    async fn fetch(&self, http: &Http) -> Result<Vec<Entity>, ProviderError> {
        let mut list: Vec<Entity> = self.send_json(http, http.get("api/states")?).await?;
        list.retain(|e| e.entity_id.contains('.'));
        Ok(list)
    }

    /// The area names of the searched entities, by entity id. Empty when the token may not
    /// render templates (only administrators may): Home Assistant answers that with 401 or 403,
    /// which says nothing about the token itself, so it does not count as a rejection, and the
    /// template is not sent with that token again (a changed token or a reloaded configuration
    /// asks once more). When the areas cannot be read for another reason, they are not asked
    /// again for [`AREA_RETRY`]; the last ones are used meanwhile.
    async fn areas(&self) -> Arc<HashMap<String, String>> {
        // No token now (a rejected one waits, or the secret cannot be read): the last areas, and
        // no wait of their own, so a new token brings them back at once.
        let Ok(token) = self.token().await else {
            return self.areas.last().unwrap_or_default();
        };
        {
            let mut used = self.areas_token.lock();
            if used.as_ref() != Some(&token) {
                self.areas.invalidate();
                *self.areas_failed.lock() = None;
                *used = Some(token.clone());
            }
        }
        let failed_recently = self
            .areas_failed
            .lock()
            .is_some_and(|at| at.elapsed() < AREA_RETRY);
        if failed_recently {
            return self.areas.last().unwrap_or_default();
        }
        if self.no_admin.lock().as_ref() == Some(&token) {
            return Arc::new(HashMap::new());
        }
        match self.areas.get(|| self.fetch_areas(&token)).await {
            Ok(a) => {
                *self.areas_failed.lock() = None;
                a
            }
            Err(e) => {
                tracing::debug!(error = %e, "Home Assistant areas not available; not asked again for a while");
                *self.areas_failed.lock() = Some(Instant::now());
                self.areas.last().unwrap_or_default()
            }
        }
    }

    /// Renders the area template with `token`.
    async fn fetch_areas(
        &self,
        token: &SecretString,
    ) -> Result<HashMap<String, String>, ProviderError> {
        // The domains are plain identifiers (checked by the configuration).
        let domains = serde_json::to_string(&self.domains()).unwrap_or_default();
        let template = format!(
            "{{% for s in states if s.domain in {domains} %}}{{% set a = area_name(s.entity_id) %}}{{% if a %}}{{{{ s.entity_id }}}}\t{{{{ a }}}}\n{{% endif %}}{{% endfor %}}"
        );
        let req = self.auth(
            &self.http,
            self.http
                .post("api/template")?
                .json(&json!({ "template": template })),
            token,
        )?;
        let body = match self.http.body(req).await {
            Ok((body, _)) => {
                self.guard.accepted();
                body
            }
            // No administrator: no areas, and not asked again with this token.
            Err(e) if matches!(e.kind(), ErrorKind::Unauthorized | ErrorKind::Forbidden) => {
                tracing::debug!(error = %e, "Home Assistant areas need an administrator's token");
                *self.no_admin.lock() = Some(token.clone());
                return Ok(HashMap::new());
            }
            Err(e) => return Err(e.into()),
        };
        let text = String::from_utf8_lossy(&body);
        Ok(text
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(id, area)| (id.trim().to_owned(), area.trim().to_owned()))
            .filter(|(id, area)| !id.is_empty() && !area.is_empty())
            .collect())
    }

    /// The page of an entity: the editor of an automation, script or scene, else its history.
    fn ui_url(&self, e: &Entity) -> String {
        let editor = match e.domain() {
            "automation" => e.attr("id").map(|id| ("automation", id)),
            "scene" => e.attr("id").map(|id| ("scene", id)),
            "script" => Some(("script", e.object_id())).filter(|(_, id)| !id.is_empty()),
            _ => None,
        };
        let url = match editor {
            Some((kind, id)) => self.page(&["config", kind, "edit", id], None),
            None => self.page(&["history"], Some(("entity_id", &e.entity_id))),
        };
        url.unwrap_or_else(|| self.cfg.url.to_string())
    }

    /// A page of the web interface.
    fn page(&self, segments: &[&str], query: Option<(&str, &str)>) -> Option<String> {
        let mut url = self.cfg.url.as_url().clone();
        url.set_query(None);
        url.set_fragment(None);
        url.path_segments_mut()
            .ok()?
            .pop_if_empty()
            .extend(segments);
        if let Some((k, v)) = query {
            url.query_pairs_mut().append_pair(k, v);
        }
        Some(url.to_string())
    }

    fn item(&self, e: &Entity, area: Option<&str>) -> Item {
        let ctx = &self.ctx;
        let domain = e.domain();
        let state = state_text(e, ctx);
        let mut parts = vec![domain_label(domain, ctx)];
        if let Some(a) = area {
            parts.push(a.to_owned());
        }
        let mut rows = vec![
            (ctx.tr("Entität", "Entity").to_owned(), e.entity_id.clone()),
            (ctx.tr("Zustand", "State").to_owned(), state.clone()),
        ];
        if let Some(a) = area {
            rows.push((ctx.tr("Bereich", "Area").to_owned(), a.to_owned()));
        }
        let unit = e.attr("temperature_unit").unwrap_or("°C");
        match domain {
            "light" => {
                if let Some(b) = e.number("brightness").filter(|_| e.is_on()) {
                    let pct = (b / 255.0 * 100.0).round();
                    parts.push(format!("{pct} %"));
                    rows.push((
                        ctx.tr("Helligkeit", "Brightness").to_owned(),
                        format!("{pct} %"),
                    ));
                } else {
                    parts.push(state.clone());
                }
            }
            "climate" => {
                let current = e.number("current_temperature");
                let target = e.target_temperature();
                if let Some(c) = current {
                    rows.push((
                        ctx.tr("Ist", "Current").to_owned(),
                        degrees(c, unit, ctx.german),
                    ));
                }
                if let Some(t) = target {
                    rows.push((
                        ctx.tr("Soll", "Target").to_owned(),
                        degrees(t, unit, ctx.german),
                    ));
                }
                parts.push(match (current, target) {
                    (Some(c), Some(t)) => format!(
                        "{} → {}",
                        degrees(c, unit, ctx.german),
                        degrees(t, unit, ctx.german)
                    ),
                    _ => state.clone(),
                });
            }
            // A scene's state is the time it was last activated.
            "scene" => {}
            _ => parts.push(state.clone()),
        }
        if domain == "media_player"
            && let Some(title) = e.attr("media_title")
        {
            rows.push((ctx.tr("Titel", "Title").to_owned(), title.to_owned()));
        }
        let mut item = Item::new(e.entity_id.clone(), e.name())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin(domain_icon(domain).to_owned()))
            .keyword(e.entity_id.clone())
            .keyword(domain.to_owned());
        if domain != "scene" {
            item = item.badge(Badge::new(state, state_tone(e)));
        }
        if let Some(a) = area {
            item = item.keyword(a.to_owned());
        }
        let open = Action::new(
            "open",
            ctx.tr("In Home Assistant öffnen", "Open in Home Assistant"),
            Risk::Safe,
            ActionKind::Open {
                target: self.ui_url(e),
            },
        );
        let quick = QUICK.contains(&domain);
        if !quick {
            item = item.action(open.clone());
        }
        for c in COMMANDS
            .iter()
            .filter(|c| c.domains.contains(&domain) && (c.when)(e))
        {
            item = item.action(Action::invoke(
                c.id,
                ctx.tr(c.de, c.en),
                c.risk,
                json!({ "entity_id": e.entity_id }),
            ));
        }
        if quick {
            item = item.action(open);
        }
        item.action(Action::copy(
            "copy-id",
            ctx.tr("Entitäts-ID kopieren", "Copy entity ID"),
            e.entity_id.clone(),
        ))
        .preview(Preview::Table(rows))
    }

    /// The current state of one entity (for the thermostat steps).
    async fn entity(&self, entity_id: &str) -> Result<Entity, ProviderError> {
        let url = self.api_url(&["states", entity_id])?;
        self.send_json(&self.http, self.http.request_url(Method::GET, url))
            .await
    }
}

/// The search provider of a Home Assistant instance.
#[derive(Debug, Clone)]
pub struct HomeAssistantProvider(pub Arc<HomeAssistant>);

#[async_trait]
impl Provider for HomeAssistantProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let h = &self.0;
        let (entities, areas) = tokio::join!(h.entities(), h.areas());
        let entities = entities?;
        let domains = h.domains();
        let items = entities
            .iter()
            .filter(|e| domains.contains(&e.domain()))
            .map(|e| h.item(e, areas.get(&e.entity_id).map(String::as_str)))
            .collect();
        Ok(common::mark_stale(items, h.cache.stale(), &h.ctx))
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let h = &self.0;
        let c = COMMANDS
            .iter()
            .find(|c| c.id == command)
            .ok_or_else(|| ProviderError::invalid(format!("unknown action {command:?}")))?;
        if args.get("entity_id").and_then(Value::as_str) != Some(item_id) {
            return Err(ProviderError::invalid(
                "the action does not belong to this entity",
            ));
        }
        let entities = h.entities().await?;
        let e = entities
            .iter()
            .find(|e| e.entity_id == item_id)
            .cloned()
            .ok_or_else(|| {
                ProviderError::invalid(format!("{item_id} is no longer in Home Assistant"))
            })?;
        let domain = e.domain().to_owned();
        if !c.domains.contains(&domain.as_str()) || !h.domains().contains(&domain.as_str()) {
            return Err(ProviderError::invalid(format!(
                "{command} does not apply to {item_id}"
            )));
        }
        let mut body = json!({ "entity_id": e.entity_id });
        let mut done = None;
        match c.data {
            Data::None => {}
            Data::Brightness(step) => body["brightness_step_pct"] = json!(step),
            Data::Temperature(direction) => {
                // From the current target, not the one the search saw.
                let fresh = h.entity(&e.entity_id).await?;
                let target = next_target(&fresh, direction).ok_or_else(|| {
                    ProviderError::invalid(format!("{item_id} has no single target temperature"))
                })?;
                body["temperature"] = json!(target);
                done = Some(degrees(
                    target,
                    fresh.attr("temperature_unit").unwrap_or("°C"),
                    h.ctx.german,
                ));
            }
        }
        let url = h.api_url(&["services", &domain, c.service])?;
        let token = h.token().await?;
        let req = h.auth(
            &h.http,
            h.http.request_url(Method::POST, url).json(&body),
            &token,
        )?;
        h.guard.note(&token, h.http.send(req).await)?;
        h.cache.invalidate();
        let name = e.name();
        let msg = match (done, h.ctx.german) {
            (Some(t), true) => format!("{name}: Soll {t}"),
            (Some(t), false) => format!("{name}: target {t}"),
            (None, true) => format!("{name}: {}", c.de),
            (None, false) => format!("{name}: {}", c.en.to_lowercase()),
        };
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for HomeAssistant {
    fn id(&self) -> String {
        common::provider_id(&KIND, &self.cfg.name)
    }

    fn name(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }

    fn interval(&self) -> Duration {
        common::poll_interval(&KIND, &self.common())
    }

    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        // The status asks now (once, without retries); the search keeps the last answer.
        let entities = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        let ctx = &self.ctx;
        let mut out = vec![
            Check::new("core", KIND.label, Health::Ok)
                .detail(format!(
                    "{} {}",
                    entities.len(),
                    ctx.tr("Entitäten", "entities")
                ))
                .url(self.cfg.url.to_string()),
        ];
        for id in &self.cfg.status_entities {
            let check = match entities.iter().find(|e| &e.entity_id == id) {
                Some(e) => {
                    let (health, detail) = entity_health(e, ctx);
                    Check::new(format!("entity/{id}"), e.name(), health)
                        .detail(detail)
                        .url(self.ui_url(e))
                }
                None => Check::new(format!("entity/{id}"), id.clone(), Health::Unknown)
                    .detail(ctx.tr("Entität nicht gefunden", "entity not found")),
            };
            out.push(check);
        }
        let updates: Vec<&Entity> = entities.iter().filter(|e| e.domain() == "update").collect();
        if !updates.is_empty() {
            let pending: Vec<String> = updates
                .iter()
                .filter(|e| e.state == "on")
                .map(|e| {
                    let title = e.attr("title").unwrap_or_else(|| e.name());
                    match e.attr("latest_version") {
                        Some(v) => format!("{title} {v}"),
                        None => title.to_owned(),
                    }
                })
                .collect();
            let (health, detail) = if pending.is_empty() {
                (
                    Health::Ok,
                    ctx.tr("keine ausstehend", "none pending").to_owned(),
                )
            } else {
                let mut named = pending
                    .iter()
                    .take(MAX_UPDATES_NAMED)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                if pending.len() > MAX_UPDATES_NAMED {
                    named.push_str(", …");
                }
                (Health::Degraded, format!("{}: {named}", pending.len()))
            };
            out.push(
                Check::new("updates", "Updates", health).detail(detail).url(
                    self.page(&["config", "updates"], None)
                        .unwrap_or_else(|| self.cfg.url.to_string()),
                ),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{body_json, body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "ha-long-lived-token-0001";

    const STATES: &str = r#"[
        {"entity_id":"light.living_room","state":"on","attributes":{"friendly_name":"Living room","brightness":128,"supported_color_modes":["brightness"]},"last_changed":"2026-10-15T10:00:00+00:00"},
        {"entity_id":"light.hall","state":"off","attributes":{"friendly_name":"Hall","supported_color_modes":["onoff"]}},
        {"entity_id":"switch.server_plug","state":"on","attributes":{"friendly_name":"Server plug"}},
        {"entity_id":"cover.garage","state":"closed","attributes":{"friendly_name":"Garage door","supported_features":3,"device_class":"garage"}},
        {"entity_id":"lock.front_door","state":"locked","attributes":{"friendly_name":"Front door"}},
        {"entity_id":"climate.office","state":"heat","attributes":{"friendly_name":"Office","current_temperature":20.5,"temperature":21.0,"min_temp":7,"max_temp":21.5,"target_temp_step":0.5}},
        {"entity_id":"script.good_night","state":"off","attributes":{"friendly_name":"Good night"}},
        {"entity_id":"scene.movie","state":"2026-10-14T20:00:00+00:00","attributes":{"friendly_name":"Movie","id":"1700000000001"}},
        {"entity_id":"automation.porch_light","state":"on","attributes":{"friendly_name":"Porch light at dusk","id":"1700000000002"}},
        {"entity_id":"media_player.tv","state":"unavailable","attributes":{"friendly_name":"TV"}},
        {"entity_id":"vacuum.robot","state":"docked","attributes":{"friendly_name":"Robot"}},
        {"entity_id":"sensor.outside","state":"12.5","attributes":{"friendly_name":"Outside","unit_of_measurement":"°C"}},
        {"entity_id":"binary_sensor.nas_online","state":"off","attributes":{"friendly_name":"NAS online","device_class":"connectivity"}},
        {"entity_id":"binary_sensor.water_leak","state":"off","attributes":{"friendly_name":"Water leak","device_class":"moisture"}},
        {"entity_id":"update.home_assistant_core_update","state":"on","attributes":{"friendly_name":"Core update","title":"Home Assistant Core","installed_version":"2026.10.0","latest_version":"2026.10.2"}},
        {"entity_id":"update.esphome","state":"off","attributes":{"friendly_name":"ESPHome update","title":"ESPHome"}},
        {"entity_id":"broken","state":"on","attributes":{}}
    ]"#;

    async fn setup(german: bool, extra: &str) -> (MockServer, HomeAssistantProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        store
            .write("scry/ha", &SecretString::new(TOKEN), None)
            .unwrap();
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.homeassistant]]\nname = \"home\"\nurl = \"{}\"\ntoken = \"credman:scry/ha\"\n{extra}",
            server.uri()
        );
        let l = scry_config::load_str(&toml);
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let cfg = l.config.integrations.homeassistant.clone().remove(0);
        (
            server,
            HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap()),
        )
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("ha {text}"),
            text: text.into(),
            keyword: Some("ha".into()),
            generation: 1,
        }
    }

    fn bearer() -> String {
        format!("Bearer {TOKEN}")
    }

    async fn mock_states(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path("/api/states"))
            .and(header("Authorization", bearer().as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_raw(STATES, "application/json"))
            .mount(server)
            .await;
    }

    async fn mock_areas(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/api/template"))
            .and(header("Authorization", bearer().as_str()))
            .and(body_string_contains("area_name(s.entity_id)"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                "light.living_room\tLiving room\nclimate.office\tOffice\n\nbad line\n",
            ))
            .mount(server)
            .await;
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    fn risk(item: &Item, id: &str) -> Risk {
        item.find_action(id).unwrap().risk
    }

    #[tokio::test]
    async fn lists_entities_of_the_domains_with_areas_and_fitting_actions() {
        let (server, p) = setup(true, "").await;
        mock_states(&server).await;
        mock_areas(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "light.living_room",
                "light.hall",
                "switch.server_plug",
                "cover.garage",
                "lock.front_door",
                "climate.office",
                "script.good_night",
                "scene.movie",
                "automation.porch_light",
                "media_player.tv",
                "vacuum.robot"
            ],
            "only the default domains; no sensors, updates or broken ids"
        );
        let by_id = |id: &str| items.iter().find(|i| i.id == id).unwrap();

        let living = by_id("light.living_room");
        assert_eq!(living.title, "Living room");
        assert_eq!(
            living.subtitle.as_deref(),
            Some("Licht · Living room · 50 %")
        );
        assert_eq!(living.badges, [Badge::new("an", Tone::Ok)]);
        assert_eq!(
            action_ids(living),
            [
                "toggle",
                "turn_off",
                "brightness_up",
                "brightness_down",
                "open",
                "copy-id"
            ]
        );
        assert_eq!(living.actions[0].title, "Umschalten");
        assert!(matches!(
            &living.actions[0].kind,
            ActionKind::Invoke { command, args } if command == "toggle" && args == &json!({"entity_id": "light.living_room"})
        ));
        assert!(living.keywords.contains(&"Living room".to_owned()));
        assert!(matches!(
            &living.find_action("open").unwrap().kind,
            ActionKind::Open { target } if *target == format!("{}/history?entity_id=light.living_room", server.uri())
        ));

        // On/off only: no brightness; off: turn on.
        assert_eq!(
            action_ids(by_id("light.hall")),
            ["toggle", "turn_on", "open", "copy-id"]
        );
        assert_eq!(
            by_id("light.hall").subtitle.as_deref(),
            Some("Licht · aus"),
            "no area"
        );

        let garage = by_id("cover.garage");
        assert_eq!(action_ids(garage), ["open", "cover.open", "copy-id"]);
        assert_eq!(risk(garage, "cover.open"), Risk::Dangerous);
        let door = by_id("lock.front_door");
        assert_eq!(action_ids(door), ["open", "lock.unlock", "copy-id"]);
        assert_eq!(risk(door, "lock.unlock"), Risk::Dangerous);

        let office = by_id("climate.office");
        assert_eq!(
            office.subtitle.as_deref(),
            Some("Thermostat · Office · 20,5 °C → 21,0 °C")
        );
        assert_eq!(
            action_ids(office),
            ["open", "climate.warmer", "climate.cooler", "copy-id"]
        );

        let script = by_id("script.good_night");
        assert_eq!(action_ids(script), ["script.run", "open", "copy-id"]);
        assert!(matches!(
            &script.find_action("open").unwrap().kind,
            ActionKind::Open { target } if target.ends_with("/config/script/edit/good_night")
        ));
        let scene = by_id("scene.movie");
        assert_eq!(action_ids(scene), ["scene.activate", "open", "copy-id"]);
        assert!(scene.badges.is_empty(), "a scene's state is a time");
        assert!(matches!(
            &scene.find_action("open").unwrap().kind,
            ActionKind::Open { target } if target.ends_with("/config/scene/edit/1700000000001")
        ));
        let automation = by_id("automation.porch_light");
        assert_eq!(
            action_ids(automation),
            [
                "automation.trigger",
                "automation.disable",
                "open",
                "copy-id"
            ]
        );
        assert!(matches!(
            &automation.find_action("open").unwrap().kind,
            ActionKind::Open { target } if target.ends_with("/config/automation/edit/1700000000002")
        ));
        let tv = by_id("media_player.tv");
        assert_eq!(
            action_ids(tv),
            ["open", "copy-id"],
            "unavailable: no actions"
        );
        assert_eq!(tv.badges[0].tone, Tone::Error);
        assert_eq!(
            action_ids(by_id("vacuum.robot")),
            ["open", "vacuum.start", "copy-id"]
        );
        for item in &items {
            for a in &item.actions {
                if matches!(a.kind, ActionKind::Invoke { .. }) {
                    assert_ne!(a.risk, Risk::Safe, "{} {}", item.id, a.id);
                }
            }
        }

        assert_eq!(p.info().keyword.as_deref(), Some("ha"));
        assert!(p.info().remote);
        // Cached: a second search does not ask again.
        let _ = p.search(&q("hall")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn configured_domains_replace_the_default_and_areas_are_optional() {
        let (server, p) = setup(false, "domains = [\"sensor\", \"light\"]\n").await;
        mock_states(&server).await;
        // A token of a user who is no administrator may not render templates.
        Mock::given(method("POST"))
            .and(path("/api/template"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["light.living_room", "light.hall", "sensor.outside"]);
        assert_eq!(items[2].subtitle.as_deref(), Some("sensor · 12.5 °C"));
        assert_eq!(items[0].subtitle.as_deref(), Some("Light · 50 %"));
        // The failed template is not asked again on every search.
        let _ = p.search(&q("")).await.unwrap();
        let templates = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/template")
            .count();
        assert_eq!(templates, 1);
    }

    /// The template's 401 for a token without administrator rights is no rejected token:
    /// status and actions work right after it, and the template is not sent with that token
    /// again, not even after the areas would be read anew.
    #[tokio::test]
    async fn a_token_without_admin_rights_keeps_status_and_actions_and_asks_areas_once() {
        let (server, p) = setup(false, "status_entities = [\"switch.server_plug\"]\n").await;
        mock_states(&server).await;
        Mock::given(method("POST"))
            .and(path("/api/template"))
            .respond_with(ResponseTemplate::new(401).set_body_string("401: Unauthorized"))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/services/switch/toggle"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("[]", "application/json"))
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 11, "the entities, without areas");
        let checks = p.0.poll().await.unwrap();
        assert_eq!(checks[0].health, Health::Ok);
        p.execute(
            "switch.server_plug",
            "toggle",
            &json!({ "entity_id": "switch.server_plug" }),
        )
        .await
        .unwrap();
        tokio::time::pause();
        tokio::time::advance(AREA_TTL + AREA_RETRY).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 11);
        assert!(p.0.poll().await.is_ok());
        let templates = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/template")
            .count();
        assert_eq!(templates, 1, "the template once per token");
    }

    #[tokio::test]
    async fn actions_call_the_service_with_the_entity() {
        let (server, p) = setup(false, "").await;
        mock_states(&server).await;
        let service = |path_: &str, body: Value| {
            Mock::given(method("POST"))
                .and(path(path_.to_owned()))
                .and(header("Authorization", bearer().as_str()))
                .and(body_json(body))
                .respond_with(ResponseTemplate::new(200).set_body_raw("[]", "application/json"))
                .expect(1)
        };
        service(
            "/api/services/light/toggle",
            json!({"entity_id": "light.living_room"}),
        )
        .mount(&server)
        .await;
        service(
            "/api/services/light/turn_on",
            json!({"entity_id": "light.living_room", "brightness_step_pct": -10}),
        )
        .mount(&server)
        .await;
        service(
            "/api/services/script/turn_on",
            json!({"entity_id": "script.good_night"}),
        )
        .mount(&server)
        .await;
        service(
            "/api/services/automation/trigger",
            json!({"entity_id": "automation.porch_light"}),
        )
        .mount(&server)
        .await;
        service(
            "/api/services/lock/unlock",
            json!({"entity_id": "lock.front_door"}),
        )
        .mount(&server)
        .await;
        service(
            "/api/services/cover/open_cover",
            json!({"entity_id": "cover.garage"}),
        )
        .mount(&server)
        .await;

        let run = |id: &'static str, cmd: &'static str| {
            let p = p.clone();
            async move {
                p.execute(id, cmd, &json!({ "entity_id": id }))
                    .await
                    .unwrap()
            }
        };
        let out = run("light.living_room", "toggle").await;
        assert_eq!(out.message.as_deref(), Some("Living room: toggle"));
        assert!(out.refresh);
        run("light.living_room", "brightness_down").await;
        run("script.good_night", "script.run").await;
        let out = run("automation.porch_light", "automation.trigger").await;
        assert_eq!(out.message.as_deref(), Some("Porch light at dusk: trigger"));
        run("lock.front_door", "lock.unlock").await;
        run("cover.garage", "cover.open").await;
        // The list was fetched again after each action.
        let reads = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/states")
            .count();
        assert_eq!(reads, 6);
    }

    #[tokio::test]
    async fn thermostat_steps_start_from_the_current_target_and_keep_its_limits() {
        let (server, p) = setup(true, "").await;
        mock_states(&server).await;
        Mock::given(method("GET"))
            .and(path("/api/states/climate.office"))
            .and(header("Authorization", bearer().as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                r#"{"entity_id":"climate.office","state":"heat","attributes":{"friendly_name":"Office","temperature":21.0,"min_temp":7,"max_temp":21.5,"target_temp_step":0.5}}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        for (cmd, target) in [("climate.warmer", 21.5), ("climate.cooler", 20.5)] {
            Mock::given(method("POST"))
                .and(path("/api/services/climate/set_temperature"))
                .and(body_json(
                    json!({"entity_id": "climate.office", "temperature": target}),
                ))
                .respond_with(ResponseTemplate::new(200).set_body_raw("[]", "application/json"))
                .expect(1)
                .mount(&server)
                .await;
            let out = p
                .execute(
                    "climate.office",
                    cmd,
                    &json!({"entity_id": "climate.office"}),
                )
                .await
                .unwrap();
            assert!(out.message.unwrap().starts_with("Office: Soll "));
        }
        let e = |t: f64, step: Option<f64>| Entity {
            entity_id: "climate.x".into(),
            state: "heat".into(),
            attributes: {
                let mut m = Map::new();
                m.insert("temperature".into(), json!(t));
                m.insert("max_temp".into(), json!(22.0));
                if let Some(s) = step {
                    m.insert("target_temp_step".into(), json!(s));
                }
                m
            },
        };
        assert_eq!(next_target(&e(21.8, None), 1), Some(22.0), "capped");
        assert_eq!(next_target(&e(20.0, Some(1.0)), -1), Some(19.0));
        assert_eq!(next_target(&e(20.1, None), 1), Some(20.6));
    }

    #[tokio::test]
    async fn foreign_entities_and_unfitting_commands_are_refused() {
        let (server, p) = setup(false, "").await;
        mock_states(&server).await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        for (id, cmd, args) in [
            (
                "light.living_room",
                "toggle",
                json!({"entity_id": "light.hall"}),
            ),
            ("light.living_room", "toggle", json!({})),
            ("light.gone", "toggle", json!({"entity_id": "light.gone"})),
            (
                "lock.front_door",
                "toggle",
                json!({"entity_id": "lock.front_door"}),
            ),
            (
                "sensor.outside",
                "toggle",
                json!({"entity_id": "sensor.outside"}),
            ),
            (
                "light.living_room",
                "homeassistant.restart",
                json!({"entity_id": "light.living_room"}),
            ),
        ] {
            let e = p.execute(id, cmd, &args).await.unwrap_err();
            assert_eq!(
                e.kind,
                scry_core::ProviderErrorKind::InvalidRequest,
                "{id} {cmd}: {e}"
            );
        }
    }

    #[tokio::test]
    async fn status_reports_entities_updates_and_the_api() {
        let (server, p) = setup(
            false,
            "status_entities = [\"binary_sensor.nas_online\", \"binary_sensor.water_leak\", \"switch.server_plug\", \"sensor.outside\", \"media_player.tv\", \"switch.gone\"]\n",
        )
        .await;
        mock_states(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| {
            checks
                .iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("no check {id}"))
        };
        assert_eq!(by_id("core").health, Health::Ok);
        assert_eq!(by_id("core").detail.as_deref(), Some("16 entities"));
        let nas = by_id("entity/binary_sensor.nas_online");
        assert_eq!(nas.health, Health::Down, "connectivity off");
        assert_eq!(nas.title, "NAS online");
        assert_eq!(nas.detail.as_deref(), Some("off"));
        assert_eq!(
            by_id("entity/binary_sensor.water_leak").health,
            Health::Ok,
            "no leak"
        );
        assert_eq!(by_id("entity/switch.server_plug").health, Health::Ok);
        let outside = by_id("entity/sensor.outside");
        assert_eq!(outside.health, Health::Ok);
        assert_eq!(outside.detail.as_deref(), Some("12.5 °C"));
        assert_eq!(by_id("entity/media_player.tv").health, Health::Down);
        assert_eq!(by_id("entity/switch.gone").health, Health::Unknown);
        let updates = by_id("updates");
        assert_eq!(updates.health, Health::Degraded);
        assert_eq!(
            updates.detail.as_deref(),
            Some("1: Home Assistant Core 2026.10.2")
        );
        assert_eq!(
            updates.url.as_deref(),
            Some(format!("{}/config/updates", server.uri()).as_str())
        );
        assert_eq!(checks.len(), 8);
        assert_eq!(p.0.id(), "homeassistant.home");
        assert_eq!(p.0.name(), "Home Assistant home");
        // Every poll asks again.
        let _ = p.0.poll().await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[test]
    fn entity_states_map_to_health() {
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let e = |id: &str, state: &str, class: Option<&str>| {
            let mut attributes = Map::new();
            if let Some(c) = class {
                attributes.insert("device_class".into(), json!(c));
            }
            Entity {
                entity_id: id.into(),
                state: state.into(),
                attributes,
            }
        };
        let h = |e: Entity| entity_health(&e, &ctx).0;
        assert_eq!(
            h(e("binary_sensor.smoke", "on", Some("smoke"))),
            Health::Down
        );
        assert_eq!(
            h(e("binary_sensor.problem", "on", Some("problem"))),
            Health::Degraded
        );
        assert_eq!(h(e("binary_sensor.power", "on", Some("power"))), Health::Ok);
        assert_eq!(
            h(e("binary_sensor.power", "off", Some("power"))),
            Health::Down
        );
        assert_eq!(
            h(e("binary_sensor.nas", "off", Some("connectivity"))),
            Health::Down
        );
        assert_eq!(h(e("binary_sensor.x", "off", None)), Health::Ok, "no class");
        assert_eq!(h(e("binary_sensor.x", "on", None)), Health::Ok);
        // Openings: closed is fine, open needs attention; motion is no problem either way.
        for class in ["door", "garage_door", "window", "opening"] {
            assert_eq!(h(e("binary_sensor.d", "off", Some(class))), Health::Ok);
            assert_eq!(
                h(e("binary_sensor.d", "on", Some(class))),
                Health::Degraded,
                "{class}"
            );
        }
        for class in ["motion", "occupancy", "vibration", "sound", "moving"] {
            assert_eq!(h(e("binary_sensor.m", "off", Some(class))), Health::Ok);
            assert_eq!(h(e("binary_sensor.m", "on", Some(class))), Health::Ok);
        }
        assert_eq!(
            h(e("binary_sensor.l", "on", Some("lock"))),
            Health::Degraded,
            "unlocked"
        );
        assert_eq!(h(e("binary_sensor.l", "off", Some("lock"))), Health::Ok);
        assert_eq!(h(e("switch.x", "off", None)), Health::Degraded);
        assert_eq!(h(e("automation.x", "off", None)), Health::Degraded);
        assert_eq!(h(e("update.x", "on", None)), Health::Degraded);
        assert_eq!(h(e("update.x", "off", None)), Health::Ok);
        assert_eq!(h(e("lock.x", "jammed", None)), Health::Down);
        assert_eq!(h(e("lock.x", "unlocked", None)), Health::Ok);
        assert_eq!(
            h(e("alarm_control_panel.x", "triggered", None)),
            Health::Down
        );
        assert_eq!(h(e("sensor.x", "off", None)), Health::Ok);
        assert_eq!(h(e("light.x", "unknown", None)), Health::Unknown);
        assert_eq!(h(e("light.x", "unavailable", None)), Health::Down);
    }

    #[tokio::test]
    async fn rejected_tokens_and_failures_are_reported_without_the_secret() {
        let (server, p) = setup(false, "").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(401).set_body_string(format!("invalid token {TOKEN}")),
            )
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains(TOKEN), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!format!("{e:?}").contains(TOKEN));

        // A new instance each: a rejected token is not sent again at once.
        let (server, p) = setup(false, "").await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403).set_body_string("forbidden"))
            .mount(&server)
            .await;
        assert_eq!(
            p.0.poll().await.unwrap_err().kind,
            scry_core::ProviderErrorKind::Unauthorized
        );
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(502))
            .mount(&server)
            .await;
        assert_eq!(
            p.0.poll().await.unwrap_err().kind,
            scry_core::ProviderErrorKind::Unavailable,
            "a 403 is no rejected token"
        );
    }

    #[tokio::test]
    async fn a_rejected_token_is_not_sent_again_on_every_search() {
        let (server, p) = setup(false, "").await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        for _ in 0..5 {
            assert_eq!(
                p.search(&q("")).await.unwrap_err().kind,
                scry_core::ProviderErrorKind::Unauthorized
            );
            assert!(p.0.poll().await.is_err());
        }
        let e = p.0.poll().await.unwrap_err();
        assert!(e.message.contains("tries again in"), "{e}");
        // The states and the areas template were asked once each, in the first search.
        let reqs = server.received_requests().await.unwrap();
        assert!(reqs.len() <= 2, "{} requests", reqs.len());
    }

    #[tokio::test]
    async fn the_status_asks_once_and_the_search_keeps_the_last_list() {
        let (server, p) = setup(false, "").await;
        mock_states(&server).await;
        mock_areas(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 11);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        assert!(p.0.poll().await.is_err());
        let states = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/states")
            .count();
        assert_eq!(states, 1, "no retries in the status");
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(items.len(), 11, "the last list");
        assert!(
            items
                .iter()
                .all(|i| i.badges.iter().any(|b| b.text == "stale"))
        );
    }

    #[tokio::test]
    async fn areas_that_fail_are_not_asked_on_every_search() {
        let (server, p) = setup(false, "").await;
        mock_states(&server).await;
        Mock::given(method("POST"))
            .and(path("/api/template"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        for _ in 0..3 {
            assert_eq!(p.search(&q("")).await.unwrap().len(), 11);
        }
        let templates = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/template")
            .count();
        // The searching client retries a server error; but only in the first search.
        assert!((1..=3).contains(&templates), "{templates}");
        let first = templates;
        tokio::time::pause();
        tokio::time::advance(AREA_RETRY).await;
        tokio::time::resume();
        let _ = p.search(&q("")).await.unwrap();
        let templates = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/api/template")
            .count();
        assert!(templates > first, "asked again after the wait");
    }

    #[tokio::test]
    async fn a_slow_server_is_reported_as_unavailable() {
        let (server, p) = setup(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(STATES, "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[tokio::test]
    async fn search_keeps_the_last_list_while_the_server_fails_but_the_status_does_not() {
        let (server, p) = setup(false, "").await;
        mock_states(&server).await;
        mock_areas(&server).await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 11);
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(p.search(&q("")).await.unwrap().len(), 11, "the last list");
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
    }

    #[tokio::test]
    async fn a_missing_token_asks_nothing() {
        let server = MockServer::start().await;
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: false,
        };
        let toml = format!(
            "[[integrations.homeassistant]]\nname = \"x\"\nurl = \"{}\"\ntoken = \"credman:scry/none\"\n",
            server.uri()
        );
        let cfg = scry_config::load_str(&toml)
            .config
            .integrations
            .homeassistant
            .remove(0);
        let p = HomeAssistantProvider(HomeAssistant::new(cfg, ctx).unwrap());
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[test]
    fn every_command_changes_something_and_fits_known_domains() {
        for c in COMMANDS {
            assert_ne!(c.risk, Risk::Safe, "{}", c.id);
            assert!(!c.domains.is_empty(), "{}", c.id);
            for d in c.domains {
                assert!(DEFAULT_DOMAINS.contains(d), "{} {d}", c.id);
            }
        }
        // Opening and unlocking are dangerous.
        for id in ["cover.open", "lock.unlock"] {
            let c = COMMANDS.iter().find(|c| c.id == id).unwrap();
            assert_eq!(c.risk, Risk::Dangerous, "{id}");
        }
    }
}
