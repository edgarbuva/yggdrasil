//! Configuración › Plugins: los instalados, sus ajustes, instalar y el catálogo.
use super::*;
use crate::input::{self, TextInput};
use crate::plugins::{
    install::{self, Entry, Staged},
    manifest::{Permission, SettingKind},
    registry::{self, Registry},
};
use std::collections::HashMap;

const WARNING: &str = "Un plugin es un programa que corre con tus permisos. Instala solo los de \
                       autores en los que confíes.";

#[derive(Default)]
pub(super) struct PluginsPage {
    /// El catálogo de la comunidad: se pide al abrir la página, no al arrancar.
    catalog: Option<Result<Vec<Entry>, String>>,
    /// Un plugin leído y comprobado que espera la confirmación para instalarse.
    pending: Option<Staged>,
    /// El plugin que se va a desinstalar, a falta de confirmarlo.
    removing: Option<String>,
    /// Campos de texto de los ajustes de los plugins, por (plugin, ajuste).
    fields: HashMap<(String, String), Entity<TextInput>>,
    _edits: Vec<Subscription>,
}

fn permission(p: &Permission) -> &'static str {
    match p {
        Permission::VaultRead => "leer la bóveda",
        Permission::VaultWrite => "escribir en la bóveda",
        Permission::Network => "usar la red",
        Permission::Process => "lanzar otros programas",
    }
}

/// Guarda un ajuste en `settings.json` de la carpeta del plugin, nunca en los de la app.
fn save_setting(dir: &Path, id: &str, value: serde_json::Value) -> io::Result<()> {
    let file = dir.join("settings.json");
    let mut saved: serde_json::Map<String, serde_json::Value> = fs_read(&file)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    saved.insert(id.to_owned(), value);
    let text = serde_json::Value::Object(saved).to_string();
    // Puede guardar claves: en Unix, solo su dueño lo lee.
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        if file.exists() {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    io::Write::write_all(&mut options.open(&file)?, text.as_bytes())
}

fn fs_read(file: &Path) -> Option<String> {
    std::fs::read_to_string(file).ok()
}

impl Settings {
    /// Al entrar en la página: pide el catálogo y prepara los campos de los ajustes.
    pub(super) fn open_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_fields(window, cx);
        if self.plugins.catalog.is_some() {
            return;
        }
        let job = cx
            .background_executor()
            .spawn(async { install::catalog().map_err(|e| e.to_string()) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.plugins.catalog = Some(result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Un campo por cada ajuste de texto de los plugins activos. Los secretos empiezan
    /// vacíos: no se enseñan, solo se cambian.
    fn plugin_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(registry) = cx.try_global::<Registry>() else {
            return;
        };
        let mut wanted = Vec::new();
        for plugin in registry.plugins.iter().filter(|p| p.enabled) {
            let Ok(m) = &plugin.manifest else { continue };
            let values = registry::settings(&plugin.dir, m);
            for spec in &m.contributes.settings {
                if matches!(spec.kind, SettingKind::Text | SettingKind::Secret) {
                    let secret = spec.kind == SettingKind::Secret;
                    let value = if secret {
                        String::new()
                    } else {
                        values[&spec.id].as_str().unwrap_or_default().to_owned()
                    };
                    wanted.push((
                        plugin.id.clone(),
                        plugin.dir.clone(),
                        spec.id.clone(),
                        value,
                        secret,
                    ));
                }
            }
        }
        for (plugin, dir, id, value, secret) in wanted {
            let key = (plugin, id.clone());
            if self.plugins.fields.contains_key(&key) {
                continue;
            }
            let field = cx.new(|cx| {
                let mut field = input::with_name(cx, value);
                field.placeholder = if secret {
                    "Escribe para cambiarla".into()
                } else {
                    "".into()
                };
                field
            });
            let edits = cx.subscribe_in(
                &field,
                window,
                move |view, field, _: &input::Edited, _, cx| {
                    let text = field.read(cx).content.to_string();
                    if let Err(e) = save_setting(&dir, &id, text.into()) {
                        view.notice = Some((false, e.to_string()));
                        cx.notify();
                    }
                },
            );
            self.plugins.fields.insert(key, field);
            self.plugins._edits.push(edits);
        }
    }

    /// Lee y comprueba lo que se quiere instalar; luego pide confirmación.
    fn stage(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<Staged, String> + Send + 'static,
    ) {
        self.busy = true;
        self.notice = None;
        cx.notify();
        let job = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(staged) => view.plugins.pending = Some(staged),
                    Err(e) => view.notice = Some((false, e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn install_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(staged) = self.plugins.pending.take() else {
            return;
        };
        // Los procesos del plugin, si ya corría una versión anterior, se cierran antes.
        let enabled: Vec<String> = storage::setting("plugins_enabled")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        Registry::reload(enabled, cx);
        self.busy = true;
        cx.notify();
        let job = cx.background_executor().spawn(async move {
            let result = install::from_folder(&staged.dir);
            drop(staged);
            result.map_err(|e| e.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(m) => {
                        install::set_enabled(&m.id, true, cx);
                        view.notice =
                            Some((true, format!("Instalado «{}» {}.", m.name, m.version)));
                        view.plugin_fields(window, cx);
                    }
                    Err(e) => view.notice = Some((false, e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn uninstall(&mut self, id: String, cx: &mut Context<Self>) {
        self.plugins.removing = None;
        // Al desactivarlo se cierran sus procesos, y luego se borra su carpeta.
        install::set_enabled(&id, false, cx);
        self.plugins.fields.retain(|(plugin, _), _| *plugin != id);
        self.busy = true;
        cx.notify();
        let job = cx.background_executor().spawn({
            let id = id.clone();
            async move { install::uninstall(&id) }
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.busy = false;
                view.notice = Some(match result {
                    Ok(()) => (true, format!("Desinstalado «{id}».")),
                    Err(e) => (false, e.to_string()),
                });
                Registry::load(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn plugins_page(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let mut page = page("Plugins")
            .child(div().text_color(t.muted).line_height(px(20.)).child(
                "Añaden secciones, vistas, botones y órdenes. Solo se ejecutan cuando los usas.",
            ))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        ui::button(
                            "plugin-folder",
                            "Instalar desde carpeta…",
                            ui::Kind::Plain,
                            !self.busy,
                            t,
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.pick(cx, |view, dir, cx| {
                                view.stage(cx, move || {
                                    install::stage_folder(&dir).map_err(|e| e.to_string())
                                })
                            })
                        })),
                    )
                    .child(
                        ui::button(
                            "plugin-archive",
                            "Instalar paquete…",
                            ui::Kind::Plain,
                            !self.busy,
                            t,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            let dialog = picker::package(cx);
                            cx.spawn(async move |this, cx| {
                                let result = dialog.await;
                                this.update(cx, |view, cx| match result {
                                    Ok(Some(file)) => view.stage(cx, move || {
                                        install::stage_archive(&file).map_err(|e| e.to_string())
                                    }),
                                    Ok(None) => {}
                                    Err(e) => {
                                        view.notice = Some((false, e));
                                        cx.notify();
                                    }
                                })
                                .ok();
                            })
                            .detach();
                        })),
                    ),
            );
        if let Some(staged) = &self.plugins.pending {
            let m = &staged.manifest;
            let asks = if m.permissions.is_empty() {
                "No pide permisos a la app.".to_owned()
            } else {
                let list: Vec<_> = m.permissions.iter().map(permission).collect();
                format!("Pide permiso para {}.", list.join(", "))
            };
            let by = if m.author.is_empty() {
                String::new()
            } else {
                format!(" de {}", m.author)
            };
            page = page.child(
                group(
                    t,
                    [row(
                        format!("Instalar «{}» {}{by}", m.name, m.version),
                        m.description.clone(),
                        t,
                    )
                    .child(
                        ui::button("plugin-cancel", "Cancelar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.plugins.pending = None;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ui::button(
                            "plugin-install",
                            "Instalar",
                            ui::Kind::Primary,
                            !self.busy,
                            t,
                        )
                        .on_click(cx.listener(|view, _, w, cx| view.install_pending(w, cx))),
                    )],
                )
                // Los permisos van en su propia línea, sin recortar: es lo que hay que leer
                // antes de instalar.
                .child(
                    div()
                        .pb(px(6.))
                        .text_size(px(12.5))
                        .text_color(t.text)
                        .child(asks),
                )
                .child(
                    div()
                        .pb(px(12.))
                        .text_size(px(12.5))
                        .text_color(t.danger)
                        .child(WARNING),
                ),
            );
        }
        page = page.child(title("Instalados", t));
        let registry = cx.try_global::<Registry>();
        let installed = registry.map(|r| r.plugins.as_slice()).unwrap_or_default();
        if installed.is_empty() {
            page = page.child(
                div()
                    .py(px(10.))
                    .text_color(t.muted)
                    .child("Aún no hay plugins."),
            );
        } else {
            let mut rows = Vec::new();
            for (i, plugin) in installed.iter().enumerate() {
                rows.extend(self.plugin_rows(i, plugin, cx));
            }
            page = page.child(group(t, rows));
        }
        page = page.child(title("Catálogo de la comunidad", t));
        page.child(match &self.plugins.catalog {
            None => div().py(px(10.)).text_color(t.muted).child("Cargando…"),
            Some(Err(e)) => div()
                .py(px(10.))
                .child(ui::problem(format!("No se pudo leer el catálogo. {e}"), t)),
            Some(Ok(entries)) if entries.is_empty() => div()
                .py(px(10.))
                .text_color(t.muted)
                .child("El catálogo está vacío."),
            Some(Ok(entries)) => group(
                t,
                entries.iter().enumerate().map(|(i, entry)| {
                    let have = installed.iter().any(|p| {
                        p.manifest
                            .as_ref()
                            .is_ok_and(|m| m.id == entry.id && m.version == entry.version)
                    });
                    let detail = format!("{} · {}", entry.version, entry.description);
                    let row = row(entry.name.clone(), detail, t);
                    if have {
                        return row.child(div().flex_none().text_color(t.muted).child("Instalado"));
                    }
                    if let Some(reason) = entry.incompatible() {
                        return row
                            .opacity(0.6)
                            .child(div().flex_none().text_color(t.muted).child(reason));
                    }
                    let entry = entry.clone();
                    row.child(
                        div().id(("catalog", i)).flex_none().child(
                            ui::button(
                                "catalog-install",
                                "Instalar",
                                ui::Kind::Plain,
                                !self.busy,
                                t,
                            )
                            .on_click(cx.listener(
                                move |view, _, _, cx| {
                                    let entry = entry.clone();
                                    view.stage(cx, move || {
                                        install::stage_catalog(&entry).map_err(|e| e.to_string())
                                    })
                                },
                            )),
                        ),
                    )
                }),
            ),
        })
    }

    /// La fila de un plugin instalado y, debajo, las de sus ajustes.
    fn plugin_rows(&self, i: usize, plugin: &registry::Plugin, cx: &Context<Self>) -> Vec<Div> {
        let t = theme::of(cx);
        let id = plugin.id.clone();
        let m = match &plugin.manifest {
            Ok(m) => m,
            Err(reason) => {
                let removing = id.clone();
                return vec![
                    row(id.clone(), reason.clone(), t).opacity(0.6).child(
                        div().id(("plugin-remove", i)).flex_none().child(
                            ui::button(
                                "plugin-remove",
                                "Desinstalar",
                                ui::Kind::Plain,
                                !self.busy,
                                t,
                            )
                            .on_click(cx.listener(
                                move |view, _, _, cx| {
                                    view.plugins.removing = Some(removing.clone());
                                    cx.notify();
                                },
                            )),
                        ),
                    ),
                ];
            }
        };
        let mut detail = vec![m.version.clone()];
        if !m.author.is_empty() {
            detail.push(m.author.clone());
        }
        if !m.permissions.is_empty() {
            detail.push(
                m.permissions
                    .iter()
                    .map(permission)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        let on = plugin.enabled;
        let (toggled, removing) = (id.clone(), id.clone());
        let mut main = row(m.name.clone(), detail.join(" · "), t);
        if self.plugins.removing.as_deref() == Some(id.as_str()) {
            let confirm = id.clone();
            main = main
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.5))
                        .text_color(t.danger)
                        .child("Se borran también sus ajustes."),
                )
                .child(
                    ui::button("plugin-keep", "No", ui::Kind::Plain, true, t).on_click(
                        cx.listener(|view, _, _, cx| {
                            view.plugins.removing = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    ui::button(
                        "plugin-remove-yes",
                        "Desinstalar",
                        ui::Kind::Danger,
                        !self.busy,
                        t,
                    )
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.uninstall(confirm.clone(), cx)),
                    ),
                );
        } else {
            main = main
                .child(
                    div().id(("plugin-remove", i)).flex_none().child(
                        ui::button(
                            "plugin-remove",
                            "Desinstalar",
                            ui::Kind::Plain,
                            !self.busy,
                            t,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.plugins.removing = Some(removing.clone());
                            cx.notify();
                        })),
                    ),
                )
                .child(
                    switch(("plugin-on", i), m.name.clone(), on, t).on_click(cx.listener(
                        move |view, _, w, cx| {
                            install::set_enabled(&toggled, !on, cx);
                            view.plugin_fields(w, cx);
                            cx.notify();
                        },
                    )),
                );
        }
        let mut rows = vec![main];
        if !on {
            return rows;
        }
        let values = registry::settings(&plugin.dir, m);
        for (n, spec) in m.contributes.settings.iter().enumerate() {
            let setting = row(spec.label.clone(), "", t).pl(px(16.));
            let (dir, key) = (plugin.dir.clone(), spec.id.clone());
            rows.push(match &spec.kind {
                SettingKind::Check => {
                    let value = values[&spec.id].as_bool().unwrap_or(false);
                    setting.child(
                        switch(
                            SharedString::from(format!("plugin-set-{i}-{n}")),
                            spec.label.clone(),
                            value,
                            t,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if let Err(e) = save_setting(&dir, &key, (!value).into()) {
                                view.notice = Some((false, e.to_string()));
                            }
                            cx.notify();
                        })),
                    )
                }
                SettingKind::Choice(options) => {
                    let chosen = values[&spec.id].as_str().unwrap_or_default().to_owned();
                    setting.child(div().flex().gap(px(4.)).children(
                        options.iter().enumerate().map(|(k, option)| {
                            let (dir, key, value) = (dir.clone(), key.clone(), option.clone());
                            div()
                                .id(SharedString::from(format!("plugin-choice-{i}-{n}-{k}")))
                                .h(px(26.))
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .rounded_md()
                                .text_size(px(12.5))
                                .cursor_pointer()
                                .bg(if *option == chosen { t.active } else { t.hover })
                                .child(option.clone())
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    if let Err(e) = save_setting(&dir, &key, value.clone().into()) {
                                        view.notice = Some((false, e.to_string()));
                                    }
                                    cx.notify();
                                }))
                        }),
                    ))
                }
                SettingKind::Text | SettingKind::Secret => {
                    let field = self
                        .plugins
                        .fields
                        .get(&(plugin.id.clone(), spec.id.clone()));
                    setting.children(field.map(|f| div().w(px(220.)).child(f.clone())))
                }
            });
        }
        rows
    }
}

// Solo en Unix: en Windows no hay permisos 0600 que comprobar.
#[cfg(all(test, unix))]
mod tests {
    use super::save_setting;

    #[test]
    fn plugin_settings_are_only_for_their_owner() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, "{}").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        save_setting(dir.path(), "clave", "secreto".into()).unwrap();
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert_eq!(saved, r#"{"clave":"secreto"}"#);
    }
}
