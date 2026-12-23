//! Ventana para importar módulos y quitar los instalados.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use anyhow::{Result, anyhow};
use egui::{Button, Context, RichText, ScrollArea, TextEdit, Ui, vec2};
use sim_lab::{Candidate, Library};

use crate::theme;

/// Lo que la ventana cambió en la carpeta de módulos.
pub enum Change {
    /// Se instaló el módulo con ese identificador.
    Installed(String),
    Removed(String),
}

/// La ventana abierta. Nada se instala hasta que alguien lo confirma.
#[derive(Default)]
pub struct Dialog {
    source: String,
    /// Módulo que se está trayendo en otro hilo.
    fetching: Option<Receiver<Result<Candidate>>>,
    candidate: Option<Candidate>,
    error: Option<String>,
    /// Módulo cuyo borrado falta confirmar.
    removing: Option<String>,
}

impl Dialog {
    /// Empieza a traer un módulo para revisarlo.
    pub fn fetch(&mut self, source: &str, library: &Library, ctx: &Context) {
        self.source = source.to_owned();
        (self.error, self.candidate) = (None, None);
        let (sender, receiver) = mpsc::channel();
        let (source, library, ctx) = (source.to_owned(), library.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = sender.send(library.fetch(&source));
            ctx.request_repaint();
        });
        self.fetching = Some(receiver);
    }

    fn receive(&mut self) {
        let Some(fetching) = &self.fetching else { return };
        let result = match fetching.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow!("la importación se interrumpió")),
        };
        self.fetching = None;
        match result {
            Ok(candidate) => self.candidate = Some(candidate),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Dibuja la ventana. Devuelve si sigue abierta, y lo que cambió.
    pub fn show(&mut self, ctx: &Context, library: &Library) -> (bool, Option<Change>) {
        self.receive();
        let mut open = true;
        let mut change = None;
        let modal = egui::Modal::new(egui::Id::unique("módulos")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading("Módulos");
            ui.label(
                RichText::new("Cuerpos y experimentos de otras personas.").color(theme::MUTED),
            );
            ui.add_space(8.0);
            match self.candidate.take() {
                Some(candidate) => change = self.review(ui, candidate),
                None => self.ask(ui, library),
            }
            if let Some(error) = &self.error {
                ui.add_space(4.0);
                ui.colored_label(theme::ERROR, format!("⚠ {error}"));
            }
            ui.add_space(8.0);
            ui.separator();
            ui.strong("Instalados");
            change = change.take().or_else(|| self.installed(ui, library));
            ui.add_space(8.0);
            open = !ui.button("Cerrar").clicked();
        });
        (open && !modal.should_close(), change)
    }

    fn ask(&mut self, ui: &mut Ui, library: &Library) {
        let busy = self.fetching.is_some();
        let label = ui.label("Una carpeta, un archivo .zip o una dirección de GitHub");
        let mut go = false;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                let field = TextEdit::singleline(&mut self.source)
                    .hint_text("https://github.com/autor/repositorio")
                    .desired_width(ui.available_width() - 96.0);
                let field = ui.add(field).labelled_by(label.id);
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let text = if busy { "Trayendo…" } else { "Revisar" };
                let ready = !self.source.trim().is_empty();
                go = ui.add_enabled(ready, Button::new(text)).clicked() || enter && ready;
            });
        });
        ui.small(
            RichText::new("También se puede soltar aquí el archivo. Revisar no instala nada.")
                .color(theme::MUTED),
        );
        if go {
            let source = self.source.clone();
            self.fetch(&source, library, ui.ctx());
        }
    }

    fn review(&mut self, ui: &mut Ui, candidate: Candidate) -> Option<Change> {
        let module = &candidate.module;
        ui.strong(&module.name);
        for line in module.summary() {
            ui.label(line);
        }
        if let Some(old) = candidate.replaces {
            ui.colored_label(theme::WARNING, format!("Reemplaza a la versión {old} instalada."));
        }
        ui.small(
            RichText::new(
                "MuJoCo leerá sus archivos, y no está pensado para los malintencionados: importe \
                 solo de quien conozca.",
            )
            .color(theme::MUTED),
        );
        let (mut install, mut discard) = (false, false);
        ui.horizontal(|ui| {
            install = ui
                .add(
                    Button::new(RichText::new("Instalar").color(theme::PAPER))
                        .fill(theme::ACCENT)
                        .min_size(vec2(96.0, 28.0)),
                )
                .clicked();
            discard = ui.button("Descartar").clicked();
        });
        if install {
            let id = module.id.clone();
            match candidate.install() {
                Ok(()) => {
                    self.source.clear();
                    return Some(Change::Installed(id));
                }
                Err(e) => self.error = Some(format!("No se pudo instalar: {e:#}")),
            }
        } else if !discard {
            self.candidate = Some(candidate);
        }
        None
    }

    fn installed(&mut self, ui: &mut Ui, library: &Library) -> Option<Change> {
        if library.modules().is_empty() {
            ui.label(RichText::new("Ninguno todavía.").color(theme::MUTED));
        }
        let mut remove = None;
        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for module in library.modules() {
                ui.horizontal(|ui| {
                    ui.label(&module.name).on_hover_text(module.summary().join("\n"));
                    let id = format!("{} {}", module.id, module.version);
                    ui.label(RichText::new(id).color(theme::MUTED));
                    if self.removing.as_ref() == Some(&module.id) {
                        ui.label("¿Quitarlo?");
                        if ui.small_button("Quitar").clicked() {
                            remove = Some(module.id.clone());
                        }
                        if ui.small_button("Conservar").clicked() {
                            self.removing = None;
                        }
                    } else if ui.small_button("Quitar…").clicked() {
                        self.removing = Some(module.id.clone());
                    }
                });
            }
        });
        let id = remove?;
        self.removing = None;
        match library.remove(&id) {
            Ok(()) => Some(Change::Removed(id)),
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                None
            }
        }
    }
}
