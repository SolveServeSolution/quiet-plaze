//! The workspace of a company's server (docs/design/cloud-teams.md): in Settings › Sync, what it holds and who
//! opens it, for a member with 在这台电脑上打开; and what its own site says while the collections are on their way.

use super::*;
use crate::design::{Button, ButtonSize, Item};
use fdl_core::remote::cloud::api::Workspace;
use gpui::prelude::FluentBuilder;

/// Those of `w`'s folders not on this device yet.
pub fn missing(s: &CloudStatus, w: &Workspace) -> Vec<(String, String)> { s.elsewhere.iter().filter(|l| w.libraries.contains(&l.id)).map(|l| (l.id.clone(), l.name.clone())).collect() }

/// Said in place of 新建合集 on a server's own site to a member with no collection here while there are some to come.
pub fn waiting(s: &CloudStatus) -> Option<String> {
    if !(crate::platform::own_site() && s.member) { return None }
    #[cfg(target_family = "wasm")]
    let told = crate::cloud::web::workspaces_told();
    #[cfg(not(target_family = "wasm"))]
    let told = true;
    (!told || s.workspaces.iter().any(|w| !w.libraries.is_empty())).then(|| tr("合集正在同步，马上就到。", "Your collections are on their way.").into())
}

/// The group; None on a server only its key opens.
pub fn group_of(s: &CloudStatus, on: &OnAct) -> Option<Div> {
    if s.workspaces.is_empty() { return None }
    let domains = s.server.as_ref().and_then(|s| s.info.as_ref()?.google.as_ref()).map(|g| g.domains.join(", "));
    let rows = s.workspaces.iter().map(|w| {
        let n = crate::localized_count!(w.libraries.len(), "{} 个文件夹", "{} folder", "{} folders", w.libraries.len());
        let desc = match &domains { Some(d) => format!("{n} · {}", crate::localized_format!("{} 的所有人", "Everyone at {}", d)), None => n };
        div().w_full().child(Item::new(w.name.clone()).description(Some(desc))
            .when(s.member && !missing(s, w).is_empty(), |i| i.child(div().relative().flex_none()
                .child(Button::outline(SharedString::from(format!("shared-open-{}", w.id))).sized(ButtonSize::Sm).label(if crate::platform::web_client() { tr("在这个浏览器中打开", "Open in this browser") } else { tr("在这台电脑上打开", "Open on This Computer") }).on_click(send(on, Act::OpenShared(w.id.clone()))))
                .children(crate::devtools::anchor_probe(format!("shared-open-{}", w.name)))))).into_any_element()
    }).collect();
    Some(crate::design::rows::group("sync-shared", Some(tr("共享工作区", "Shared Workspace")), rows))
}
