<script lang="ts">
  import {
    Activity,
    AppWindow,
    BatteryCharging,
    Bell,
    Bluetooth,
    Box,
    Calculator,
    Clipboard,
    Clock,
    Cloud,
    Container,
    Copy,
    Database,
    Download,
    ExternalLink,
    File,
    FileText,
    Folder,
    GitBranch,
    Globe,
    HardDrive,
    HeartPulse,
    House,
    Image,
    Info,
    KeyRound,
    Keyboard,
    Languages,
    LayoutGrid,
    Lightbulb,
    Link,
    List,
    Lock,
    LogOut,
    Monitor,
    Moon,
    Mouse,
    Network,
    NotebookText,
    Palette,
    Play,
    Power,
    Printer,
    RefreshCw,
    RotateCw,
    Route,
    Search,
    Server,
    Settings,
    Shield,
    Sparkles,
    Square,
    Terminal,
    Trash2,
    TriangleAlert,
    TvMinimalPlay,
    User,
    Volume2,
    Wifi,
    Wrench,
  } from '@lucide/svelte';
  import ScryMark from './ScryMark.svelte';
  import type { Component } from 'svelte';
  import { fileIconUrl, remoteIconUrl } from './fileicon';
  import type { Icon } from './types';

  let { icon = undefined, size = 20 }: { icon?: Icon | null; size?: number } = $props();

  const builtin: Record<string, Component> = {
    activity: Activity,
    alert: TriangleAlert,
    app: AppWindow,
    apps: LayoutGrid,
    battery: BatteryCharging,
    bell: Bell,
    bluetooth: Bluetooth,
    box: Box,
    calculator: Calculator,
    clipboard: Clipboard,
    clock: Clock,
    cloud: Cloud,
    container: Container,
    copy: Copy,
    database: Database,
    download: Download,
    drive: HardDrive,
    external: ExternalLink,
    file: FileText,
    folder: Folder,
    git: GitBranch,
    globe: Globe,
    home: House,
    image: Image,
    info: Info,
    key: KeyRound,
    keyboard: Keyboard,
    language: Languages,
    light: Lightbulb,
    link: Link,
    list: List,
    lock: Lock,
    logout: LogOut,
    monitor: Monitor,
    moon: Moon,
    mouse: Mouse,
    network: Network,
    note: NotebookText,
    palette: Palette,
    play: Play,
    power: Power,
    printer: Printer,
    pulse: HeartPulse,
    refresh: RefreshCw,
    restart: RotateCw,
    route: Route,
    scry: ScryMark,
    sparkles: Sparkles,
    search: Search,
    server: Server,
    settings: Settings,
    shield: Shield,
    stop: Square,
    stream: TvMinimalPlay,
    terminal: Terminal,
    tools: Wrench,
    trash: Trash2,
    user: User,
    vm: Monitor,
    volume: Volume2,
    wifi: Wifi,
    window: AppWindow,
  };

  /** Only https and inline images are shown; anything else falls back to a generic icon. A web
   *  image is fetched by the backend (`scry-icon`): the web view loads nothing from the network. */
  function imageUrl(url: string): string | null {
    if (url.startsWith('data:image/')) return url;
    if (url.startsWith('https://')) return remoteIconUrl(url);
    return null;
  }

  const Builtin = $derived(icon?.type === 'builtin' ? (builtin[icon.value] ?? Search) : File);
  /** The icon that could not be loaded (then the generic one is shown). */
  let failed = $state<string | null>(null);
</script>

{#if icon?.type === 'file' && failed !== icon.value}
  {@const target = icon.value}
  <img class="icon-img" src={fileIconUrl(target, size)} alt="" width={size} height={size} onerror={() => (failed = target)} />
{:else if icon?.type === 'url' && failed !== icon.value && imageUrl(icon.value)}
  {@const target = icon.value}
  <img class="icon-img" src={imageUrl(target)} alt="" width={size} height={size} onerror={() => (failed = target)} />
{:else if icon?.type === 'glyph'}
  <span class="glyph" style:font-size="{size * 0.9}px" aria-hidden="true">{icon.value}</span>
{:else}
  <Builtin size={size} strokeWidth={1.75} aria-hidden="true" />
{/if}

<style>
  .icon-img {
    object-fit: contain;
    border-radius: 4px;
  }

  .glyph {
    display: inline-flex;
    width: 1.2em;
    justify-content: center;
    line-height: 1;
  }
</style>
