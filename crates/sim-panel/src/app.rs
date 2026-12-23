use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result};
use egui::{
    Align, Button, CentralPanel, Frame, Grid, Key, Layout, Margin, RichText, ScrollArea, Slider,
    Stroke, TextEdit, Ui, vec2,
};
use egui_plot::{HoverPosition, Line, Plot, PlotPoints};
use sim_core::{NamedMeasure, RigidInfo, Simulation};
use sim_lab::{
    Catalog, Command, Experiment, Library, Live, Pace, Progress, Sample, SavedState, Session,
    StateStore, Status, list_experiments, list_live, list_module_experiments, machine::CpuBudget,
    open_recording, open_state,
};

use crate::{
    form::{self, number},
    modules::{Change, Dialog},
    render::Renderer,
    theme::{self, decimal, thousands},
    viewport::Viewpoint,
};

/// Carpetas con las que trabaja el panel.
pub struct Folders {
    /// Donde están los archivos `.toml`.
    pub experiments: PathBuf,
    /// Donde se guardan los estados.
    pub states: PathBuf,
    /// Donde se instalan los módulos.
    pub modules: PathBuf,
    /// Donde otros programas dejan ver lo que simulan.
    pub live: PathBuf,
}

/// Un experimento de la carpeta, y la copia que se edita antes de iniciarlo.
struct Entry {
    original: Experiment,
    draft: Experiment,
    /// Identificador y nombre del módulo que lo trajo.
    module: Option<(String, String)>,
}

/// Una sesión abierta.
struct Tab {
    title: String,
    session: Session,
    viewpoint: Viewpoint,
    world: usize,
    shown: usize,
    speed: f64,
    free: bool,
    ticks: u32,
    notices: u64,
    saves: u64,
    places: u64,
}

/// Cada cuánto se busca qué simulan otros programas.
const LOOK: Duration = Duration::from_secs(1);

struct Message {
    text: String,
    error: bool,
    since: Instant,
}

/// Simulación que se está creando en otro hilo, para no congelar la ventana.
type Pending = Receiver<Result<(Experiment, Simulation, bool)>>;

/// La aplicación.
pub struct Panel {
    ctx: egui::Context,
    renderer: Renderer,
    folders: Folders,
    store: StateStore,
    catalog: Arc<Catalog>,
    budget: CpuBudget,
    entries: Vec<Entry>,
    selected: usize,
    pending: Option<Pending>,
    tabs: Vec<Tab>,
    active: usize,
    states: Vec<SavedState>,
    state_name: String,
    /// Estado cuyo borrado falta confirmar.
    removing: Option<PathBuf>,
    messages: VecDeque<Message>,
    /// La ventana de módulos, si está abierta.
    modules: Option<Dialog>,
    /// Lo que simulan otros programas, y cuándo se buscó.
    live: Vec<Live>,
    looked: Option<Instant>,
    /// La que hay que abrir apenas aparezca.
    awaited: Option<String>,
}

impl Panel {
    /// Ofrece las capas y los controles de `catalog`. Falla si no hay una tarjeta gráfica
    /// utilizable.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        folders: Folders,
        catalog: Catalog,
        budget: CpuBudget,
    ) -> Result<Self> {
        theme::apply(&cc.egui_ctx);
        let state =
            cc.wgpu_render_state.clone().context("no hay aceleración gráfica disponible")?;
        let mut panel = Self {
            ctx: cc.egui_ctx.clone(),
            renderer: Renderer::new(state),
            store: StateStore::new(&folders.states),
            folders,
            catalog: Arc::new(catalog),
            budget,
            entries: Vec::new(),
            selected: 0,
            pending: None,
            tabs: Vec::new(),
            active: 0,
            states: Vec::new(),
            state_name: String::new(),
            removing: None,
            messages: VecDeque::new(),
            modules: None,
            live: Vec::new(),
            looked: None,
            awaited: None,
        };
        panel.load_experiments();
        panel.load_states();
        Ok(panel)
    }

    /// Abre la simulación que otro programa muestra con ese nombre, en cuanto haya algo que ver.
    pub fn await_live(&mut self, name: String) {
        self.awaited = Some(name);
    }

    /// Busca qué simulan otros programas.
    fn look_for_live(&mut self) {
        self.ctx.request_repaint_after(LOOK);
        if self.looked.is_some_and(|last| last.elapsed() < LOOK) {
            return;
        }
        self.looked = Some(Instant::now());
        self.live = list_live(&self.folders.live);
        let found = self.live.iter().find(|live| self.awaited.as_ref() == Some(&live.name));
        if let Some(live) = found.cloned() {
            self.awaited = None;
            self.watch(live);
        }
    }

    /// Abre una pestaña para mirarla, o va a la que ya la mira.
    fn watch(&mut self, live: Live) {
        let open = |tab: &Tab| tab.session.live && tab.title == live.name;
        if let Some(i) = self.tabs.iter().position(open) {
            self.active = i;
            return;
        }
        let (title, ctx) = (live.name.clone(), self.ctx.clone());
        let catalog = Catalog::clone(&self.catalog);
        match Session::watch(live, catalog, move || ctx.request_repaint()) {
            Ok(session) => self.show(title, session),
            Err(e) => self.report(format!("No se pudo abrir: {e:#}"), true),
        }
    }

    /// Relee los módulos y los experimentos. Conserva los cambios hechos en el panel si el
    /// archivo no cambió.
    fn load_experiments(&mut self) {
        let (library, problems) = Library::open(&self.folders.modules);
        for problem in problems {
            self.report(format!("Ignorado, {problem}"), true);
        }
        Arc::make_mut(&mut self.catalog).set_library(library);
        let list = match list_experiments(&self.folders.experiments, &self.catalog) {
            Ok(list) => list,
            Err(e) => return self.report(format!("{e:#}"), true),
        };
        let own = list.into_iter().map(|result| (None, result));
        let catalog = self.catalog.clone();
        let theirs = list_module_experiments(&catalog)
            .into_iter()
            .map(|(module, result)| (Some((module.id.clone(), module.name.clone())), result));
        let mut before = std::mem::take(&mut self.entries);
        for (module, result) in own.chain(theirs) {
            match result {
                Ok(original) => {
                    let known =
                        before.iter().position(|e| e.original == original && e.module == module);
                    self.entries.push(match known {
                        Some(i) => before.swap_remove(i),
                        None => Entry { draft: original.clone(), original, module },
                    });
                }
                Err(e) => self.report(format!("Experimento ignorado: {e:#}"), true),
            }
        }
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
    }

    fn load_states(&mut self) {
        let (states, problems) = self.store.list();
        self.states = states;
        for problem in problems {
            self.report(format!("Estado ilegible: {problem}"), true);
        }
    }

    fn report(&mut self, text: String, error: bool) {
        self.messages.push_back(Message { text, error, since: Instant::now() });
    }

    /// Crea una simulación en otro hilo. Si `play`, arranca apenas esté lista.
    fn prepare(
        &mut self,
        play: bool,
        build: impl FnOnce() -> Result<(Experiment, Simulation)> + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ =
                sender.send(build().map(|(experiment, simulation)| (experiment, simulation, play)));
            ctx.request_repaint();
        });
        self.pending = Some(receiver);
    }

    fn start_selected(&mut self) {
        let experiment = self.entries[self.selected].draft.clone();
        let catalog = self.catalog.clone();
        self.prepare(true, move || {
            let simulation = experiment.build(&catalog)?;
            Ok((experiment, simulation))
        });
    }

    fn receive_pending(&mut self) {
        let Some(pending) = &self.pending else { return };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("la preparación se interrumpió"))
            }
        };
        self.pending = None;
        let opened = result
            .and_then(|(experiment, simulation, play)| self.open(experiment, simulation, play));
        if let Err(e) = opened {
            self.report(format!("No se pudo iniciar: {e:#}"), true);
        }
    }

    fn open(&mut self, experiment: Experiment, simulation: Simulation, play: bool) -> Result<()> {
        let name = &experiment.nombre;
        let title = (1..)
            .map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") })
            .find(|title| self.tabs.iter().all(|t| t.title != *title))
            .expect("la secuencia es infinita");
        let ctx = self.ctx.clone();
        let session = Session::start(experiment, simulation, self.store.clone(), move || {
            ctx.request_repaint()
        })?;
        let worlds = session.status().info.worlds;
        if play {
            session.send(Command::Play);
        }
        self.show(title, session);
        let tab = &mut self.tabs[self.active];
        tab.shown = worlds.min(16);
        tab.watch();
        Ok(())
    }

    fn show(&mut self, title: String, session: Session) {
        self.tabs.push(Tab {
            title,
            shown: 1,
            viewpoint: Viewpoint::default(),
            world: 0,
            speed: 1.0,
            free: false,
            ticks: 10,
            notices: 0,
            saves: 0,
            places: 0,
            session,
        });
        self.active = self.tabs.len() - 1;
    }

    /// Trae los avisos de las sesiones, también de las que no están a la vista.
    fn collect_notices(&mut self) {
        let mut saved = false;
        let mut new = Vec::new();
        for tab in &mut self.tabs {
            let status = tab.session.status();
            let count = (status.notice_count - tab.notices) as usize;
            let skip = status.notices.len().saturating_sub(count);
            new.extend(
                status
                    .notices
                    .iter()
                    .skip(skip)
                    .map(|n| (format!("{}: {}", tab.title, n.text), n.error)),
            );
            saved |= status.saves != tab.saves;
            (tab.notices, tab.saves) = (status.notice_count, status.saves);
            // En otra escena, las cosas están en otra parte.
            if status.places != tab.places {
                tab.places = status.places;
                tab.viewpoint.reframe();
            }
        }
        for (text, error) in new {
            self.report(text, error);
        }
        if saved {
            self.load_states();
        }
    }

    fn experiments_panel(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("iniciar")
            .frame(Frame::new().inner_margin(Margin::symmetric(0, 12)))
            .show_separator_line(false)
            .show(ui, |ui| {
                let ready = self.pending.is_none() && !self.entries.is_empty();
                let text =
                    if self.pending.is_some() { "Preparando…" } else { "Iniciar simulación" };
                let button = Button::new(RichText::new(text).color(theme::PAPER).size(16.0))
                    .fill(if ready { theme::ACCENT } else { theme::MUTED });
                let size = vec2(ui.available_width(), 38.0);
                if ui.add_enabled_ui(ready, |ui| ui.add_sized(size, button)).inner.clicked() {
                    self.start_selected();
                }
                ui.small(
                    RichText::new(format!(
                        "Usa hasta {} de los {} hilos de este equipo",
                        self.budget.allowed, self.budget.total
                    ))
                    .color(theme::MUTED),
                );
            });
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.live_section(ui);
                ui.horizontal(|ui| {
                    ui.heading("Experimentos");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Recargar").on_hover_text("Volver a leer la carpeta").clicked()
                        {
                            self.load_experiments();
                        }
                    });
                });
                if self.entries.is_empty() {
                    ui.label(format!(
                        "No hay experimentos en «{}». Agregue un archivo .toml y pulse Recargar.",
                        self.folders.experiments.display()
                    ));
                    return;
                }
                ui.add_space(4.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut above = None;
                    for (i, entry) in self.entries.iter().enumerate() {
                        if let Some((id, name)) =
                            entry.module.as_ref().filter(|m| above != Some(*m))
                        {
                            above = entry.module.as_ref();
                            ui.add_space(6.0);
                            ui.small(RichText::new(name).color(theme::MUTED)).on_hover_text(id);
                        }
                        let mut button = Button::new(&entry.original.nombre)
                            .selected(i == self.selected)
                            .frame_when_inactive(false)
                            .min_size(vec2(ui.available_width(), 28.0));
                        if i == self.selected {
                            button = button.fill(theme::TINT);
                        }
                        if entry.draft != entry.original {
                            button = button.right_text(
                                RichText::new("modificado").small().color(theme::MUTED),
                            );
                        }
                        if ui.add(button).clicked() {
                            self.selected = i;
                        }
                    }
                });
                ui.add_space(6.0);
                if ui
                    .button("Módulos…")
                    .on_hover_text("Importar cuerpos y experimentos de otras personas")
                    .clicked()
                {
                    self.modules = Some(Dialog::default());
                }
                ui.add_space(8.0);
                let Entry { original, draft, .. } = &mut self.entries[self.selected];
                ui.label(RichText::new(&original.descripcion).color(theme::MUTED));
                ui.add_space(8.0);
                ui.separator();
                form::show(ui, draft, original, &self.catalog, self.budget.allowed);
                if draft != original {
                    ui.add_space(6.0);
                    if ui.button("Restaurar valores").clicked() {
                        *draft = original.clone();
                    }
                }
            });
        });
    }

    /// Lo que se puede mirar, si hay algo.
    fn live_section(&mut self, ui: &mut Ui) {
        if self.live.is_empty() {
            return;
        }
        ui.heading("En marcha");
        ui.small(
            RichText::new("Las mueve otro programa. Mirarlas no cambia nada.").color(theme::MUTED),
        );
        ui.add_space(4.0);
        let mut chosen = None;
        for live in &self.live {
            let button = Button::new(&live.name)
                .right_text(RichText::new(&live.experiment.nombre).small().color(theme::MUTED))
                .truncate()
                .min_size(vec2(ui.available_width(), 28.0));
            if ui.add(button).on_hover_text(&live.experiment.descripcion).clicked() {
                chosen = Some(live.clone());
            }
        }
        ui.add_space(12.0);
        if let Some(live) = chosen {
            self.watch(live);
        }
    }

    fn modules_window(&mut self, ctx: &egui::Context) {
        // Un archivo que se suelta sobre la ventana se ofrece para importar.
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|file| file.path().to_owned()));
        if let Some(path) = dropped {
            let dialog = self.modules.get_or_insert_default();
            dialog.fetch(&path.to_string_lossy(), self.catalog.library(), ctx);
        }
        let Some(dialog) = &mut self.modules else { return };
        let (open, change) = dialog.show(ctx, self.catalog.library());
        if !open {
            self.modules = None;
        }
        match change {
            Some(Change::Installed(id)) => {
                self.load_experiments();
                let of =
                    |entry: &Entry| entry.module.as_ref().is_some_and(|(module, _)| *module == id);
                if let Some(first) = self.entries.iter().position(of) {
                    self.selected = first;
                    // Ya se puede iniciar: la ventana estorbaría.
                    self.modules = None;
                }
                self.report(format!("Módulo {id} instalado"), false);
            }
            Some(Change::Removed(id)) => {
                self.load_experiments();
                self.report(format!("Módulo {id} quitado"), false);
            }
            None => {}
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui) {
        let mut close = None;
        ui.horizontal_wrapped(|ui| {
            for (i, tab) in self.tabs.iter().enumerate() {
                let active = i == self.active;
                Frame::new()
                    .fill(if active { theme::PAPER } else { theme::PANEL })
                    .stroke(Stroke::new(1.0, if active { theme::ACCENT } else { theme::LINE }))
                    .corner_radius(4)
                    .inner_margin(Margin { left: 4, right: 2, top: 1, bottom: 1 })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let icon = if tab.session.status().running { "▶" } else { "⏸" };
                        let label = RichText::new(format!("{icon} {}", tab.title));
                        if ui.add(Button::new(label).frame(false)).clicked() {
                            self.active = i;
                        }
                        let cross = Button::new(RichText::new("✖").small().color(theme::MUTED));
                        let cross = ui.add(cross.frame(false).min_size(vec2(22.0, 22.0)));
                        cross.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                true,
                                format!("Cerrar {}", tab.title),
                            )
                        });
                        if cross.on_hover_text("Cerrar sin guardar").clicked() {
                            close = Some(i);
                        }
                    });
            }
        });
        if let Some(i) = close {
            self.tabs.remove(i);
            if self.active > i || self.active == self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    fn message_strip(&mut self, ui: &mut Ui) {
        // Los errores quedan hasta que se cierran; lo demás se va solo.
        let life = Duration::from_secs(6);
        self.messages.retain(|m| m.error || m.since.elapsed() < life);
        let mut dismissed = None;
        for (i, message) in self.messages.iter().enumerate().take(3) {
            if !message.error {
                ui.ctx().request_repaint_after(life.saturating_sub(message.since.elapsed()));
            }
            let (icon, color) =
                if message.error { ("⚠", theme::ERROR) } else { ("✔", theme::ACCENT) };
            ui.horizontal(|ui| {
                ui.colored_label(color, icon);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Cerrar aviso").clicked() {
                        dismissed = Some(i);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let label = egui::Label::new(&message.text);
                        // Un error dice qué hacer, y tiene que leerse entero.
                        let label = if message.error { label.wrap() } else { label.truncate() };
                        ui.add(label).on_hover_text(&message.text);
                    });
                });
            });
        }
        if let Some(i) = dismissed {
            self.messages.remove(i);
        }
    }

    fn states_section(&mut self, ui: &mut Ui, status: Option<&Status>) {
        ui.heading("Estados guardados");
        let tab = status.and(self.tabs.get(self.active));
        if let (Some(tab), Some(status)) = (tab, status) {
            ui.horizontal(|ui| {
                let suggestion = format!("{} s", decimal(status.time, 2));
                let width = ui.available_width() - 84.0;
                let field = ui.add_sized(
                    [width, 28.0],
                    TextEdit::singleline(&mut self.state_name)
                        .hint_text(&suggestion)
                        .align(egui::Align2::LEFT_CENTER),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Nombre del estado")
                });
                if ui.add_sized([76.0, 28.0], Button::new("Guardar")).clicked() || enter {
                    let name = std::mem::take(&mut self.state_name);
                    let name = if name.trim().is_empty() { suggestion } else { name };
                    tab.session.send(Command::Save(name));
                }
            });
        }
        let current = match tab {
            Some(tab) => tab.session.experiment.nombre.clone(),
            None => match self.entries.get(self.selected) {
                Some(entry) => entry.original.nombre.clone(),
                None => return,
            },
        };
        let (mut open, mut repeat) = (None, None);
        let mut remove = None;
        let mut any = false;
        for state in self.states.iter().filter(|s| s.experiment.nombre == current) {
            any = true;
            Frame::new()
                .fill(theme::PAPER)
                .corner_radius(4)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(&state.name).strong()).truncate());
                    ui.small(
                        RichText::new(format!(
                            "{} s simulados, {}, {}",
                            decimal(state.time, 2),
                            match state.experiment.mundos {
                                1 => "1 mundo".to_owned(),
                                n => format!("{} mundos", thousands(n as u64)),
                            },
                            ago(state.created)
                        ))
                        .color(theme::MUTED),
                    );
                    ui.horizontal(|ui| {
                        if self.removing.as_ref() == Some(&state.path) {
                            ui.label("¿Borrar el archivo?");
                            if ui.small_button("Borrar").clicked() {
                                remove = Some(state.clone());
                            }
                            if ui.small_button("Conservar").clicked() {
                                self.removing = None;
                            }
                            return;
                        }
                        let idle = self.pending.is_none();
                        if state.experiment.is_recorded()
                            && ui
                                .add_enabled(idle, Button::new("Repetir").small())
                                .on_hover_text(
                                    "Repite la sesión desde el principio, sin el cerebro",
                                )
                                .clicked()
                        {
                            repeat = Some(state.path.clone());
                        }
                        // Un cerebro en marcha no puede volver atrás.
                        if let Some(tab) = tab.filter(|_| !state.experiment.has_brain()) {
                            let compatible =
                                state.experiment.is_compatible(&tab.session.experiment);
                            if ui
                                .add_enabled(compatible, Button::new("Volver aquí").small())
                                .on_hover_text("Lleva esta simulación al estado guardado")
                                .on_disabled_hover_text(
                                    "Se guardó con otra configuración: ábralo aparte",
                                )
                                .clicked()
                            {
                                tab.session.send(Command::Return(state.path.clone()));
                            }
                        }
                        let text = if tab.is_some() { "Abrir aparte" } else { "Abrir" };
                        if ui
                            .add_enabled(idle, Button::new(text).small())
                            .on_hover_text("Lo abre en pausa como una simulación nueva")
                            .clicked()
                        {
                            open = Some(state.path.clone());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Button::new("Borrar…").small().frame(false)).clicked() {
                                self.removing = Some(state.path.clone());
                            }
                        });
                    });
                });
        }
        if !any {
            ui.label(
                RichText::new(if tab.is_some() {
                    "Guarde el instante actual para volver a él o repetirlo con otros cambios."
                } else {
                    "Este experimento todavía no tiene estados. Se guardan con la simulación abierta."
                })
                .color(theme::MUTED),
            );
        }
        if let Some(path) = open {
            let catalog = self.catalog.clone();
            self.prepare(false, move || open_state(&path, &catalog));
        }
        if let Some(path) = repeat {
            let catalog = self.catalog.clone();
            self.prepare(true, move || open_recording(&path, &catalog));
        }
        if let Some(state) = remove {
            match self.store.remove(&state) {
                Ok(()) => self.report(format!("Estado «{}» borrado", state.name), false),
                Err(e) => self.report(format!("{e:#}"), true),
            }
            self.removing = None;
            self.load_states();
        }
    }
}

impl eframe::App for Panel {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.receive_pending();
        self.collect_notices();
        self.look_for_live();
        self.modules_window(ui.ctx());

        let side = Frame::new().fill(theme::PANEL).inner_margin(Margin {
            left: 16,
            right: 14,
            top: 14,
            bottom: 0,
        });
        egui::Panel::left("experimentos")
            .exact_size(300.0)
            .resizable(false)
            .frame(side)
            .show(ui, |ui| self.experiments_panel(ui));

        // Copia para no retener el candado mientras se dibuja.
        let status = self.tabs.get(self.active).map(|tab| tab.session.status().clone());
        egui::Panel::right("mediciones").exact_size(320.0).resizable(false).frame(side).show(
            ui,
            |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if let Some(status) = &status {
                        measurements(ui, status);
                        ui.add_space(10.0);
                    }
                    // Quien la mueve decide qué guarda.
                    if self.tabs.get(self.active).is_none_or(|tab| !tab.session.live) {
                        self.states_section(ui, status.as_ref());
                    }
                    ui.add_space(14.0);
                });
            },
        );

        CentralPanel::default().frame(Frame::new().fill(theme::PANEL)).show(ui, |ui| {
            let bar = Frame::new().fill(theme::PANEL).inner_margin(Margin::symmetric(12, 8));
            if !self.tabs.is_empty() {
                egui::Panel::top("pestañas").frame(bar).show(ui, |ui| self.tab_strip(ui));
            }
            if !self.messages.is_empty() {
                egui::Panel::top("avisos").frame(bar).show(ui, |ui| self.message_strip(ui));
            }
            // Si se acaba de cerrar una pestaña, la copia puede ser de otra sesión.
            match (self.tabs.get_mut(self.active), &status) {
                (Some(tab), Some(status)) => {
                    egui::Panel::bottom("controles")
                        .frame(bar)
                        .show(ui, |ui| tab.controls(ui, status));
                    let renderer = &mut self.renderer;
                    CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
                        let geoms = status.info.geoms.len();
                        if status.views.iter().all(|v| v.positions.len() == geoms) {
                            tab.viewpoint.show(ui, renderer, &status.info, &status.views);
                        }
                    });
                }
                _ => welcome(ui),
            }
        });
    }
}

fn welcome(ui: &mut Ui) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() * 0.4);
        ui.heading("No hay simulaciones abiertas");
        ui.label("Elija un experimento a la izquierda y pulse «Iniciar simulación».");
        ui.label("También puede abrir un estado guardado a la derecha.");
    });
}

impl Tab {
    /// Pide los mundos que se muestran, empezando por el elegido.
    fn watch(&mut self) {
        let worlds = self.session.status().info.worlds;
        self.shown = self.shown.min(worlds);
        self.world = self.world.min(worlds - 1);
        let list = (0..self.shown).map(|i| (self.world + i) % worlds).collect();
        self.session.send(Command::Watch(list));
        self.viewpoint.reframe();
    }

    fn controls(&mut self, ui: &mut Ui, status: &Status) {
        if self.session.live {
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                ui.strong(if status.running { "En vivo" } else { "Esperando a que siga…" });
                ui.label("La mueve otro programa: cerrar esta pestaña no la detiene.");
            });
        } else {
            self.commands(ui, status);
        }
        ui.horizontal_wrapped(|ui| self.view_controls(ui, status));
    }

    fn commands(&mut self, ui: &mut Ui, status: &Status) {
        // Atajos, salvo que se esté escribiendo.
        let typing = ui.ctx().egui_wants_keyboard_input();
        let pressed = |ui: &Ui, key| !typing && ui.input(|i| i.key_pressed(key));

        ui.horizontal_wrapped(|ui| {
            let (text, command) = if status.running {
                ("⏸ Pausar", Command::Pause)
            } else {
                ("▶ Continuar", Command::Play)
            };
            let play = ui.add(Button::new(text).min_size(vec2(108.0, 30.0)));
            if play.on_hover_text("Barra espaciadora").clicked() || pressed(ui, Key::Space) {
                self.session.send(command);
            }
            let step = ui.add(Button::new("Avanzar").min_size(vec2(0.0, 30.0)));
            if step.on_hover_text("Pausa y avanza esta cantidad de ticks").clicked() {
                self.session.send(Command::Step(self.ticks));
            }
            let unit = if self.ticks == 1 { " tick" } else { " ticks" };
            let ticks = ui.add(number(&mut self.ticks, 1..=100_000).speed(0.2).suffix(unit));
            ui.ctx().accesskit_node_builder(ticks.id, |node| node.set_label("Cantidad de ticks"));
            if pressed(ui, Key::ArrowRight) {
                self.session.send(Command::Step(1));
            }
            if ui
                .add(Button::new("↺ Reiniciar").min_size(vec2(0.0, 30.0)))
                .on_hover_text("Vuelve al instante cero")
                .clicked()
            {
                self.session.send(Command::Reset);
                self.viewpoint.reframe();
            }

            ui.separator();
            let label = ui.label("Velocidad");
            let mut changed = ui
                .add_enabled(
                    !self.free,
                    Slider::new(&mut self.speed, 0.05..=20.0)
                        .logarithmic(true)
                        .suffix("x")
                        .max_decimals(2)
                        .custom_parser(theme::parse),
                )
                .labelled_by(label.id)
                .changed();
            if ui
                .add_enabled(!self.free && self.speed != 1.0, Button::new("1x"))
                .on_hover_text("Tiempo real")
                .clicked()
            {
                self.speed = 1.0;
                changed = true;
            }
            changed |= ui
                .checkbox(&mut self.free, "Sin límite")
                .on_hover_text("Tan rápido como permita el equipo")
                .changed();
            if changed {
                let pace = if self.free { Pace::Free } else { Pace::Speed(self.speed) };
                self.session.send(Command::Pace(pace));
            }
        });
    }

    fn view_controls(&mut self, ui: &mut Ui, status: &Status) {
        let worlds = status.info.worlds;
        if worlds > 1 && !self.session.live {
            let label = ui.label("Mundo");
            let mut changed = ui
                .add(number(&mut self.world, 0..=worlds - 1).speed(0.1))
                .labelled_by(label.id)
                .on_hover_text("El que se mide y se sigue con la cámara")
                .changed();
            ui.label("Mostrar");
            for count in [1, 4, 16, 64] {
                if count == 1 || count / 4 < worlds {
                    let count = count.min(worlds);
                    let choice = ui.selectable_value(&mut self.shown, count, count.to_string());
                    changed |= choice.changed();
                }
            }
            if changed {
                self.watch();
            }
            ui.separator();
        }
        ui.checkbox(&mut self.viewpoint.follow, "Seguir con la cámara");
        if ui.button("Encuadrar").clicked() {
            self.viewpoint.reframe();
        }
        ui.label(RichText::new("¿Cómo mover la vista?").color(theme::MUTED)).on_hover_text(
            "Arrastrar: girar\nMayús + arrastrar: desplazar\nRueda: acercar o alejar\nDoble clic: encuadrar",
        );
    }
}

fn measurements(ui: &mut Ui, status: &Status) {
    let info: &RigidInfo = &status.info;
    ui.heading("Mediciones")
        .on_hover_text("Del mundo elegido. Altura y rapidez, de su primer cuerpo");
    Grid::new("medidas").num_columns(2).spacing([12.0, 5.0]).min_col_width(130.0).show(ui, |ui| {
        let mut row = |name: &str, value: String| {
            ui.label(RichText::new(name).color(theme::MUTED));
            ui.label(value);
            ui.end_row();
        };
        row("Tiempo simulado", format!("{} s", decimal(status.time, 2)));
        row("Tick", thousands(status.tick));
        let speed = match status.speed {
            s if s >= 100.0 => thousands(s as u64),
            s => decimal(s, 2),
        };
        row(
            "Velocidad lograda",
            if status.running { format!("{speed}x") } else { "en pausa".into() },
        );
        row(
            "Pasos por segundo",
            if status.running { thousands(status.world_ticks as u64) } else { "en pausa".into() },
        );
        if let Some(view) = status.views.first() {
            row("Contactos", view.contacts.to_string());
        }
        for (NamedMeasure { channel, measure }, reading) in
            info.measures.iter().zip(&status.readings)
        {
            let hint = format!("Canal {channel}");
            ui.label(RichText::new(&measure.name).color(theme::MUTED)).on_hover_text(&hint);
            let value = match (measure.flag, info.worlds) {
                (false, _) => format!("{} {}", decimal(reading.value as f64, 3), measure.unit),
                (true, 1) => (if reading.value > 0.0 { "sí" } else { "no" }).to_owned(),
                (true, worlds) => format!("en {} de {worlds} mundos", reading.worlds),
            };
            let mut text = RichText::new(value);
            if measure.flag && reading.value > 0.0 {
                text = text.strong().color(theme::ACCENT);
            }
            ui.label(text).on_hover_text(hint);
            ui.end_row();
        }
    });
    if let Some(progress) = &status.attempts {
        attempts(ui, progress, info.dt, status.tick);
    }
    if let Some(control) = &status.control {
        ui.label(control);
    }
    if status.lagging {
        ui.colored_label(
            theme::WARNING,
            "⚠ No se alcanza la velocidad pedida. La física no cambia: solo va más lenta.",
        );
    }
    if status.unstable_worlds > 0 {
        ui.colored_label(
            theme::ERROR,
            format!(
                "⚠ {} mundos dieron valores inválidos. Pruebe con un tick más corto.",
                status.unstable_worlds
            ),
        );
    }
    ui.add_space(6.0);
    let history = &status.history;
    chart(ui, "Altura del centro de masa", "m", history, 0.1, |s| s.height);
    chart(ui, "Rapidez", "m/s", history, 0.5, |s| s.speed);
    let scale = history.iter().map(|s| s.energy.abs()).fold(0.0, f64::max);
    chart(ui, "Energía del mundo", "J", history, (scale * 0.05).max(0.1), |s| s.energy);
}

fn attempts(ui: &mut Ui, progress: &Progress, dt: f64, tick: u64) {
    let Progress { tally, current } = progress;
    let share = |achieved: u64, of: u64| match of {
        0 => "ninguno todavía".to_owned(),
        _ => format!("{achieved} de {of} ({} %)", decimal(100.0 * achieved as f64 / of as f64, 0)),
    };
    ui.add_space(6.0);
    ui.strong("Intentos").on_hover_text("La tarea vuelve a empezar sola cada vez que termina");
    Grid::new("intentos").num_columns(2).spacing([12.0, 5.0]).min_col_width(130.0).show(ui, |ui| {
        let mut row = |name: &str, value: String, hint: &str| {
            ui.label(RichText::new(name).color(theme::MUTED)).on_hover_text(hint);
            ui.label(value).on_hover_text(hint);
            ui.end_row();
        };
        let seconds = decimal((tick.saturating_sub(current.start)) as f64 * dt, 1);
        let now = format!("n.º {}, {seconds} s", thousands(current.number + 1));
        row("En curso", now, "En el mundo elegido");
        row(
            "Logrados",
            share(tally.achieved, tally.finished),
            "De los terminados, en todos los mundos",
        );
        if tally.finished > tally.recent as u64 {
            let recent = share(tally.recent_achieved as u64, tally.recent as u64);
            row("Últimamente", recent, "Sirve para ver si mejora con la práctica");
        }
    });
}

/// `span` es el rango vertical mínimo, para no agrandar variaciones insignificantes.
fn chart(
    ui: &mut Ui,
    title: &str,
    unit: &'static str,
    history: &VecDeque<Sample>,
    span: f64,
    value: fn(&Sample) -> f64,
) {
    let points: Vec<[f64; 2]> =
        history.iter().map(|s| [s.time, value(s)]).filter(|p| p[1].is_finite()).collect();
    ui.horizontal(|ui| {
        ui.label(title);
        if let Some(last) = points.last() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(format!("{} {unit}", decimal(last[1], 2)));
            });
        }
    });
    let (low, high) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let (middle, half) = match points.is_empty() {
        true => (0.0, span / 2.0),
        false => ((low + high) / 2.0, ((high - low) / 2.0).max(span / 2.0)),
    };
    Plot::new(title)
        .height(86.0)
        .show_background(false)
        .grid_color(theme::MUTED.gamma_multiply(0.45))
        .show_axes([true, true])
        .y_axis_min_width(38.0)
        .x_axis_formatter(|mark, _| format!("{} s", trim(mark.value)))
        .y_axis_formatter(|mark, _| trim(mark.value))
        .label_formatter(move |position| match position {
            HoverPosition::NearDataPoint { position, .. } => Some(format!(
                "{} {unit}\na los {} s",
                decimal(position.y, 3),
                decimal(position.x, 2)
            )),
            HoverPosition::Elsewhere { .. } => None,
        })
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_axis_zoom_drag(false)
        .include_y(middle - half)
        .include_y(middle + half)
        .show(ui, |plot| {
            plot.line(Line::new(title, PlotPoints::from(points)).color(theme::ACCENT).width(2.0));
        });
}

/// Número corto para los ejes, sin ceros de más.
fn trim(value: f64) -> String {
    let text = decimal(value, 3);
    match text.contains(',') {
        true => text.trim_end_matches('0').trim_end_matches(',').to_owned(),
        false => text,
    }
}

/// Cuánto hace que se creó algo.
fn ago(created: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match now.saturating_sub(created) {
        s if s < 60 => "recién".to_owned(),
        s if s < 3600 => format!("hace {} min", s / 60),
        s if s < 86_400 => format!("hace {} h", s / 3600),
        s if s < 172_800 => "hace 1 día".to_owned(),
        s => format!("hace {} días", s / 86_400),
    }
}
