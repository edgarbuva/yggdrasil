//! La grabadora: el botón con el tiempo mientras graba y el enlace en la hoja.
use super::{panes::Tab, *};
use crate::recorder::{self, Permission, Recording};

const DENIED: &str = "Drasil no tiene permiso para usar el micrófono. Dáselo en los ajustes de \
                      privacidad del sistema y vuelve a probar.";

pub(super) struct Live {
    recording: Recording,
    /// Cuenta los segundos y vigila que siga entrando sonido.
    _tick: Task<()>,
    /// Al salir de la app se cierra el archivo: a medias, un `.m4a` no se puede oír.
    _quit: Subscription,
}

impl Workspace {
    /// La orden de la paleta: graba en la hoja abierta, o para.
    pub(super) fn toggle_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return self.stop_recording(cx);
        }
        let tab = self.panes.current();
        let note = (tab.path()).is_some_and(|p| p.extension().is_some_and(|e| e == "md"));
        match tab.editor.clone().filter(|_| note) {
            Some(editor) => self.record_in(editor, window, cx),
            None => self.announce("Abre la hoja en la que quieras grabar.", cx),
        }
    }

    /// Graba y pone el enlace en el cursor de `editor`, pidiendo antes el micrófono.
    pub(super) fn record_in(
        &mut self,
        editor: Entity<input::TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.recording.is_some() {
            return self.announce("Ya estás grabando. Para esa grabación antes.", cx);
        }
        match recorder::permission() {
            Permission::Yes => self.start_recording(editor, window, cx),
            Permission::No => {
                self.explorer.error = Some(DENIED.into());
                cx.notify();
            }
            Permission::Ask => {
                let (send, mut answer) = tokio::sync::mpsc::unbounded_channel();
                recorder::ask(move |granted| {
                    send.send(granted).ok();
                });
                cx.spawn_in(window, async move |this, cx| {
                    let granted = answer.recv().await.unwrap_or(false);
                    this.update_in(cx, |v, window, cx| {
                        if granted && v.recording.is_none() {
                            v.start_recording(editor, window, cx);
                        } else if !granted {
                            v.explorer.error = Some(DENIED.into());
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    fn start_recording(
        &mut self,
        editor: Entity<input::TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let recording = match Recording::start(&self.vault.path.join(header::FOLDER)) {
            Ok(recording) => recording,
            Err(e) => {
                self.explorer.error = Some(format!("No se pudo grabar. {e}"));
                return cx.notify();
            }
        };
        // El enlace entra ya: si algo se tuerce, la hoja sabe dónde está lo grabado.
        if let Some(path) = self.path_from(&editor, &recording.path) {
            editor.update(cx, |editor, cx| editor.insert_file(&path, window, cx));
        }
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let going = this.update(cx, |v, cx| {
                    let alive = v.recording.as_mut().is_some_and(|l| l.recording.alive());
                    if !alive {
                        v.stop_recording(cx);
                        v.explorer.error =
                            Some("La grabación se cortó: el sistema dejó de dar sonido.".into());
                    }
                    cx.notify();
                    alive
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        });
        let view = cx.weak_entity();
        let quit = cx.on_app_quit(move |_, cx| {
            view.update(cx, |v, _| v.recording.take()).ok();
            async {}
        });
        self.recording = Some(Live {
            recording,
            _tick: tick,
            _quit: quit,
        });
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        let Some(live) = self.recording.take() else {
            return;
        };
        match live.recording.stop() {
            Ok(path) => {
                let name = label(&path);
                self.announce(format!("«{name}» está en adjuntos."), cx);
            }
            Err(e) => self.explorer.error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// La ruta de `file` contada desde la carpeta de la hoja de `editor`.
    pub(super) fn path_from(
        &self,
        editor: &Entity<input::TextInput>,
        file: &Path,
    ) -> Option<String> {
        let note = self
            .panes
            .tabs()
            .find(|tab| tab.editor.as_ref() == Some(editor))
            .and_then(Tab::path)?;
        let depth = note.strip_prefix(&self.vault.path).ok()?.iter().count() - 1;
        let inner = file.strip_prefix(&self.vault.path).ok()?;
        let inner: Vec<_> = inner.iter().map(|p| p.to_string_lossy()).collect();
        Some(format!("{}{}", "../".repeat(depth), inner.join("/")))
    }

    /// El botón flotante mientras se graba.
    pub(super) fn recording_pill(&self, cx: &Context<Self>) -> Option<Div> {
        let live = self.recording.as_ref()?;
        let t = theme::of(cx);
        Some(
            div().absolute().bottom(px(24.)).right(px(24.)).child(
                ui::surface(t)
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pl(px(14.))
                    .pr(px(8.))
                    .py(px(6.))
                    .rounded(t.round(8.))
                    .child(div().size(px(9.)).rounded_full().bg(t.danger_fill))
                    .child(format!(
                        "Grabando {}",
                        recorder::clock(live.recording.elapsed())
                    ))
                    .child(
                        ui::button("stop-recording", "Parar", ui::Kind::Primary, true, t)
                            .on_click(cx.listener(|v, _, _, cx| v.stop_recording(cx))),
                    ),
            ),
        )
    }
}
