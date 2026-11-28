//! Windows notifications (toasts).
//!
//! Windows shows a toast only for an application it knows by its `AppUserModelID`: the MSI's
//! Start menu shortcut carries Scry's identifier (`dev.scry.launcher`, see
//! `app/tauri.conf.json`). A copy started without the installer gets no toast; the caller treats
//! that as best effort.

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastTemplateType};
use windows::core::{HSTRING, IInspectable, Interface};

/// A toast that was shown. Keep it while a click on it should still do something: the click
/// handler lives as long as the notification object.
pub struct Toast {
    _notification: ToastNotification,
}

impl std::fmt::Debug for Toast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Toast")
    }
}

/// Fills the two text lines of `ToastText02`.
fn content(title: &str, text: &str) -> windows::core::Result<XmlDocument> {
    let xml = ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02)?;
    let nodes = xml.GetElementsByTagName(&HSTRING::from("text"))?;
    for (i, value) in [title, text].into_iter().enumerate() {
        let node = nodes.Item(i as u32)?;
        let text = xml.CreateTextNode(&HSTRING::from(value))?;
        node.AppendChild(&text.cast::<windows::Data::Xml::Dom::IXmlNode>()?)?;
    }
    Ok(xml)
}

/// Shows a toast with a title and one line of text for the application `app_id`; `on_click`
/// runs (on a thread of Windows) when the user clicks it while Scry runs.
pub fn show(
    app_id: &str,
    title: &str,
    text: &str,
    on_click: impl Fn() + Send + Sync + 'static,
) -> windows::core::Result<Toast> {
    let toast = ToastNotification::CreateToastNotification(&content(title, text)?)?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, _| {
            on_click();
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)?;
    Ok(Toast {
        _notification: toast,
    })
}
