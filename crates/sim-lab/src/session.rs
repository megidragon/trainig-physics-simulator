use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::Result;
use sim_core::{Current, RigidInfo, Simulation, Tally, WorldView};

use crate::{Catalog, Experiment, Live, Saved, StateStore, live::Frame, states};

/// Cada cuánto se publica el estado para quien mira.
const PUBLISH: Duration = Duration::from_millis(16);
/// Tiempo máximo de cálculo sin atender órdenes.
const BUDGET: Duration = Duration::from_millis(8);
/// Atraso a partir del cual se deja de intentar recuperar el ritmo.
const MAX_BACKLOG: Duration = Duration::from_millis(250);
const HISTORY: usize = 1200;
const NOTICES: usize = 50;

/// Relación entre el tiempo simulado y el real. Nunca cambia la duración de un tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Segundos simulados por segundo real.
    Speed(f64),
    /// Tan rápido como permita el equipo.
    Free,
}

/// Orden para una [`Session`]. Se atienden en orden, entre un tick y el siguiente.
#[derive(Clone, Debug)]
pub enum Command {
    /// Avanza según el ritmo vigente.
    Play,
    Pause,
    /// Pausa y avanza esa cantidad de ticks.
    Step(u32),
    /// Cambia el ritmo, sin iniciar ni pausar.
    Pace(Pace),
    /// Vuelve al instante cero.
    Reset,
    /// Mundos que se quieren ver. No influye en la simulación.
    Watch(Vec<usize>),
    /// Guarda con ese nombre.
    Save(String),
    /// Vuelve a un estado del mismo experimento.
    Return(PathBuf),
}

/// Mensaje para quien usa el simulador.
#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// Medición del primer mundo observado.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Segundos simulados.
    pub time: f64,
    /// Altura del centro de masa del primer cuerpo, en metros.
    pub height: f64,
    /// Rapidez de ese centro de masa, en m/s.
    pub speed: f64,
    /// Energía mecánica del mundo entero, en julios.
    pub energy: f64,
}

/// Lo que dice un medidor.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    /// En el primer mundo observado.
    pub value: f32,
    /// En cuántos mundos es mayor que cero. Sirve para las que se cumplen o no.
    pub worlds: usize,
}

/// Cómo van los intentos de una tarea que se repite.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    /// De todos los mundos.
    pub tally: Tally,
    /// El que está en curso en el primer mundo observado.
    pub current: Current,
}

/// Lo último que se sabe de una sesión.
#[derive(Clone, Debug)]
pub struct Status {
    /// La escena a la que pertenece lo demás.
    pub info: Arc<RigidInfo>,
    pub running: bool,
    pub pace: Pace,
    pub tick: u64,
    /// Segundos simulados.
    pub time: f64,
    /// Velocidad lograda, en segundos simulados por segundo real.
    pub speed: f64,
    /// Ticks por segundo sumando todos los mundos.
    pub world_ticks: f64,
    /// No se alcanza la velocidad pedida.
    pub lagging: bool,
    /// Cómo va el control, si tiene algo que contar.
    pub control: Option<String>,
    /// Una por cada medida de [`RigidInfo::measures`]. Vacío si no se pudo medir.
    pub readings: Vec<Reading>,
    /// Solo si la tarea se repite.
    pub attempts: Option<Progress>,
    /// Mundos que en algún momento dieron valores inválidos.
    pub unstable_worlds: usize,
    /// Los mundos pedidos con [`Command::Watch`].
    pub views: Vec<WorldView>,
    /// Mediciones recientes, de la más antigua a la más nueva.
    pub history: VecDeque<Sample>,
    /// Avisos recientes, del más antiguo al más nuevo.
    pub notices: VecDeque<Notice>,
    /// Crece con cada aviso, para detectar los nuevos.
    pub notice_count: u64,
    /// Crece con cada estado guardado.
    pub saves: u64,
    /// Crece cuando otro programa pasa a una escena con otras cosas.
    pub places: u64,
}

impl Status {
    fn new(info: RigidInfo) -> Self {
        Self {
            info: Arc::new(info),
            running: false,
            pace: Pace::Speed(1.0),
            tick: 0,
            time: 0.0,
            speed: 0.0,
            world_ticks: 0.0,
            lagging: false,
            control: None,
            readings: Vec::new(),
            attempts: None,
            unstable_worlds: 0,
            views: Vec::new(),
            history: VecDeque::new(),
            notices: VecDeque::new(),
            notice_count: 0,
            saves: 0,
            places: 0,
        }
    }

    /// Apunta en la historia lo que se ve ahora.
    fn remember(&mut self) {
        let Some(view) = self.views.first() else { return };
        let sample = Sample {
            time: self.time,
            height: view.com[2],
            speed: view.velocity.iter().map(|v| v * v).sum::<f64>().sqrt(),
            energy: view.potential_energy + view.kinetic_energy,
        };
        if self.history.back().is_none_or(|last| last.time < self.time) {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(sample);
        }
    }

    fn notify(&mut self, text: String, error: bool) {
        if self.notices.len() == NOTICES {
            self.notices.pop_front();
        }
        self.notices.push_back(Notice { text, error });
        self.notice_count += 1;
    }
}

/// Un experimento en marcha, en su propio hilo.
///
/// Se controla con [`Command`] y se observa con [`status`](Self::status). Al soltarla,
/// el hilo termina.
pub struct Session {
    pub experiment: Experiment,
    /// La mueve otro programa: solo se puede mirar, y las órdenes no hacen nada.
    pub live: bool,
    commands: Option<Sender<Command>>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Lanza la sesión en pausa. `wake` se llama cada vez que hay algo nuevo para mostrar.
    pub fn start(
        experiment: Experiment,
        simulation: Simulation,
        store: StateStore,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let status = Arc::new(Mutex::new(Status::new(simulation.info().clone())));
        let (commands, receiver) = mpsc::channel();
        let mut runner = Runner {
            experiment: experiment.clone(),
            simulation,
            store,
            wake: Box::new(wake),
            status: status.clone(),
            running: false,
            steps: 0,
            pace: Pace::Speed(1.0),
            anchor: (Instant::now(), 0),
            watch: vec![0],
            views: Vec::new(),
            readings: Vec::new(),
            measured: (Instant::now(), Duration::ZERO),
            tick_cost: 1e-4,
            meter: Meter::new(0),
            lagged: None,
            published: Instant::now(),
        };
        runner.publish(true);
        let thread = std::thread::Builder::new()
            .name(format!("sesión {}", experiment.nombre))
            .spawn(move || runner.run(receiver))?;
        Ok(Self { experiment, live: false, commands: Some(commands), status, thread: Some(thread) })
    }

    /// Mira una simulación que mueve otro programa. Si ese programa sigue con otro
    /// experimento, se ve el nuevo.
    pub fn watch(live: Live, catalog: Catalog, wake: impl Fn() + Send + 'static) -> Result<Self> {
        let status = Arc::new(Mutex::new(Status::new(RigidInfo::default())));
        let (commands, receiver) = mpsc::channel();
        let mut watcher = Watcher {
            path: live.path,
            catalog,
            wake: Box::new(wake),
            status: status.clone(),
            experiment: None,
            last: 0,
            seen: Instant::now(),
            tick: 0,
            meter: Meter::new(0),
        };
        let thread = std::thread::Builder::new()
            .name(format!("en vivo {}", live.name))
            .spawn(move || watcher.run(receiver))?;
        let commands = Some(commands);
        Ok(Self { experiment: live.experiment, live: true, commands, status, thread: Some(thread) })
    }

    /// Envía una orden sin esperar a que se cumpla.
    pub fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // Si el hilo terminó por un error, el aviso ya está en el estado.
            let _ = commands.send(command);
        }
    }

    /// Lo último publicado. Conviene soltarlo pronto: mientras tanto la sesión no puede
    /// publicar.
    pub fn status(&self) -> MutexGuard<'_, Status> {
        lock(&self.status)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Runner {
    experiment: Experiment,
    simulation: Simulation,
    store: StateStore,
    wake: Box<dyn Fn() + Send>,
    status: Arc<Mutex<Status>>,
    running: bool,
    /// Ticks pedidos con [`Command::Step`] que esperan al control.
    steps: u32,
    pace: Pace,
    /// Instante real y tick desde los que se mide el ritmo.
    anchor: (Instant, u64),
    watch: Vec<usize>,
    views: Vec<WorldView>,
    readings: Vec<Reading>,
    /// Cuándo se midió por última vez, y cuánto tardó.
    measured: (Instant, Duration),
    /// Segundos reales que cuesta un tick, estimados sobre la marcha.
    tick_cost: f64,
    meter: Meter,
    lagged: Option<Instant>,
    published: Instant,
}

impl Runner {
    fn run(&mut self, commands: Receiver<Command>) {
        loop {
            let before = self.running || self.steps > 0;
            let mut wait = None;
            if self.running {
                wait = self.advance();
            } else if self.steps > 0 {
                let done = self.tick(self.steps);
                self.steps = self.steps.saturating_sub(done);
            }
            let busy = self.running || self.steps > 0;
            if before && !busy {
                // Se detuvo sola, por un error o porque terminó, y ahora va a esperar.
                self.publish(true);
            }
            let command = match (busy, wait) {
                // En pausa no se consume CPU.
                (false, _) => match commands.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                },
                (true, wait) => match commands.recv_timeout(wait.unwrap_or(Duration::ZERO)) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
            };
            if let Some(command) = command {
                self.handle(command);
                while let Ok(command) = commands.try_recv() {
                    self.handle(command);
                }
                self.publish(true);
            } else {
                self.publish(false);
            }
        }
    }

    /// Avanza lo que corresponda al ritmo. Devuelve cuánto esperar si va adelantado.
    fn advance(&mut self) -> Option<Duration> {
        let budget = ((BUDGET.as_secs_f64() / self.tick_cost) as u64).clamp(1, 100_000);
        let ticks = match self.pace {
            Pace::Free => budget,
            Pace::Speed(speed) => {
                let per_tick = self.simulation.info().dt / speed;
                let elapsed = self.anchor.0.elapsed().as_secs_f64();
                let done = self.simulation.tick() - self.anchor.1;
                let due = (elapsed / per_tick) as u64;
                if due <= done {
                    let next = (done + 1) as f64 * per_tick - elapsed;
                    return Some(Duration::from_secs_f64(next.clamp(0.0, 0.01)));
                }
                let pending = due - done;
                if pending as f64 * per_tick > MAX_BACKLOG.as_secs_f64() {
                    // No llega: se renuncia al atraso y se informa. Agrandar el tick
                    // para compensar cambiaría la física.
                    self.lagged = Some(Instant::now());
                    self.anchor = (Instant::now(), self.simulation.tick());
                }
                pending.min(budget)
            }
        };
        self.tick(ticks as u32);
        None
    }

    /// Avanza y devuelve cuántos ticks dio: menos de los pedidos si hay que esperar al
    /// control. La espera es corta, para seguir atendiendo órdenes.
    fn tick(&mut self, ticks: u32) -> u32 {
        let start = Instant::now();
        let done = match self.simulation.run(ticks, BUDGET) {
            Ok(done) => done,
            Err(error) => {
                (self.running, self.steps) = (false, 0);
                self.notify(format!("La simulación se detuvo: {error:#}"), true);
                return 0;
            }
        };
        if self.simulation.finished() {
            (self.running, self.steps) = (false, 0);
            self.notify("La grabación terminó".into(), false);
        }
        if done == ticks {
            let cost = start.elapsed().as_secs_f64() / ticks as f64;
            self.tick_cost += 0.2 * (cost - self.tick_cost);
        }
        done
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play => {
                (self.running, self.steps) = (true, 0);
                self.restart_clock();
            }
            Command::Pause => (self.running, self.steps) = (false, 0),
            Command::Step(ticks) => {
                (self.running, self.steps) = (false, ticks);
                let done = self.tick(ticks);
                self.steps = self.steps.saturating_sub(done);
            }
            Command::Pace(pace) => {
                self.pace = match pace {
                    Pace::Speed(s) if !(s.is_finite() && s > 0.0) => return,
                    pace => pace,
                };
                self.restart_clock();
            }
            Command::Reset => {
                self.steps = 0;
                match self.simulation.reset() {
                    Ok(()) => self.clear_history(),
                    Err(e) => self.notify(format!("No se pudo reiniciar: {e:#}"), true),
                }
                self.restart_clock();
            }
            Command::Watch(mut worlds) => {
                worlds.retain(|&w| w < self.simulation.info().worlds);
                if worlds.first() != self.watch.first() {
                    self.clear_history();
                }
                self.watch = worlds;
            }
            Command::Save(name) => {
                match self.store.save(&name, &self.experiment, &mut self.simulation) {
                    Ok(Saved { path, note }) => {
                        lock(&self.status).saves += 1;
                        let note = note.map(|note| format!(". {note}")).unwrap_or_default();
                        self.notify(format!("Estado guardado en {}{note}", path.display()), false);
                    }
                    Err(e) => self.notify(format!("No se pudo guardar: {e:#}"), true),
                }
                self.restart_clock();
            }
            Command::Return(path) => {
                self.steps = 0;
                match states::return_to(&path, &self.experiment, &mut self.simulation) {
                    Ok(()) => {
                        self.clear_history();
                        self.notify(
                            format!("Estado cargado: tick {}", self.simulation.tick()),
                            false,
                        );
                    }
                    Err(e) => self.notify(format!("No se pudo cargar: {e:#}"), true),
                }
                self.restart_clock();
            }
        }
    }

    /// El tiempo que pasó en pausa o guardando no cuenta como atraso.
    fn restart_clock(&mut self) {
        self.anchor = (Instant::now(), self.simulation.tick());
        self.meter = Meter::new(self.simulation.tick());
        self.lagged = None;
    }

    fn clear_history(&mut self) {
        lock(&self.status).history.clear();
    }

    fn notify(&mut self, text: String, error: bool) {
        lock(&self.status).notify(text, error);
    }

    /// Con muchos mundos medir lleva su tiempo: se espacia para que casi no frene.
    fn measure(&mut self, force: bool) {
        let (last, cost) = self.measured;
        let count = self.simulation.info().measures.len();
        if count == 0 || !force && last.elapsed() < 20 * cost {
            return;
        }
        let start = Instant::now();
        let world = self.watch.first().copied().unwrap_or(0);
        // Si falla, la simulación también va a fallar al avanzar, y ahí se avisa.
        let values = self.simulation.measure().unwrap_or_default();
        self.readings.clear();
        if !values.is_empty() {
            self.readings.extend((0..count).map(|i| Reading {
                value: values[world * count + i],
                worlds: values.iter().skip(i).step_by(count).filter(|v| **v > 0.0).count(),
            }));
        }
        self.measured = (Instant::now(), start.elapsed());
    }

    fn publish(&mut self, force: bool) {
        if !force && self.published.elapsed() < PUBLISH {
            return;
        }
        self.published = Instant::now();
        // Se calcula fuera del candado, para no frenar a quien dibuja.
        self.views.resize_with(self.watch.len(), WorldView::default);
        for (view, &world) in self.views.iter_mut().zip(&self.watch) {
            self.simulation.view(world, view);
        }
        self.measure(force);
        let (tick, time) = (self.simulation.tick(), self.simulation.time());
        let ticks_per_second = self.meter.update(tick, self.running);
        let info = self.simulation.info();
        let (dt, worlds) = (info.dt, info.worlds);
        let unstable = self.simulation.unstable_worlds();
        let control = self.simulation.control_status();
        let world = self.watch.first().copied().unwrap_or(0);
        let attempts = self
            .simulation
            .attempts()
            .map(|attempts| Progress { tally: attempts.tally(), current: attempts.current(world) });

        let mut status = lock(&self.status);
        status.running = self.running;
        status.pace = self.pace;
        status.tick = tick;
        status.time = time;
        status.speed = ticks_per_second * dt;
        status.world_ticks = ticks_per_second * worlds as f64;
        status.lagging = self.lagged.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        status.unstable_worlds = unstable;
        status.control = control;
        status.attempts = attempts;
        status.readings.clone_from(&self.readings);
        // Se intercambian los búferes en vez de copiarlos.
        std::mem::swap(&mut status.views, &mut self.views);
        status.remember();
        drop(status);
        (self.wake)();
    }
}

/// Sin un cuadro nuevo durante este tiempo, se ve en pausa.
const STILL: Duration = Duration::from_secs(1);

/// Publica lo que muestra otro programa.
struct Watcher {
    path: PathBuf,
    catalog: Catalog,
    wake: Box<dyn Fn() + Send>,
    status: Arc<Mutex<Status>>,
    /// El de la escena preparada.
    experiment: Option<Experiment>,
    /// La hora del último cuadro, y cuándo se leyó.
    last: u64,
    seen: Instant,
    tick: u64,
    meter: Meter,
}

impl Watcher {
    fn run(&mut self, commands: Receiver<Command>) {
        // Nadie obedece las órdenes: solo dicen si todavía hay quien mire.
        while !matches!(commands.recv_timeout(PUBLISH), Err(RecvTimeoutError::Disconnected)) {
            self.look();
        }
    }

    fn look(&mut self) {
        let Some(frame) = Frame::read(&self.path).filter(|frame| frame.hora != self.last) else {
            let mut status = lock(&self.status);
            if status.running && self.seen.elapsed() > STILL {
                status.running = false;
                drop(status);
                (self.wake)();
            }
            return;
        };
        (self.last, self.seen) = (frame.hora, Instant::now());
        // Se prepara fuera del candado, para no frenar a quien dibuja.
        let other = self.experiment.as_ref() != Some(&frame.experimento);
        let moved = self.experiment.as_ref().is_some_and(|before| {
            (&before.modelo, &before.agrega)
                != (&frame.experimento.modelo, &frame.experimento.agrega)
        });
        let scene = other.then(|| scene(&frame.experimento, &self.catalog));
        self.experiment = Some(frame.experimento.clone());
        let again = other || frame.tick < self.tick;
        if again {
            self.meter = Meter::new(frame.tick);
        }
        self.tick = frame.tick;
        let rate = self.meter.update(frame.tick, true);

        let mut status = lock(&self.status);
        if again {
            status.history.clear();
        }
        status.places += moved as u64;
        match scene {
            Some(Ok(info)) => status.info = Arc::new(info),
            Some(Err(error)) => {
                status.notify(format!("No se puede dibujar esta escena: {error:#}"), true);
            }
            None => {}
        }
        let info = status.info.clone();
        status.running = true;
        (status.tick, status.time) = (frame.tick, frame.tiempo);
        status.speed = rate * info.dt;
        status.world_ticks = rate * info.worlds as f64;
        status.unstable_worlds = frame.inestables;
        status.control.clone_from(&frame.control);
        status.attempts = frame.attempts();
        let reading = |&(value, worlds): &(f32, usize)| Reading { value, worlds };
        status.readings = frame.medidas.iter().map(reading).collect();
        status.views = vec![frame.into_view()];
        status.remember();
        drop(status);
        (self.wake)();
    }
}

/// La escena de un experimento, sin quien lo mueve.
fn scene(experiment: &Experiment, catalog: &Catalog) -> Result<RigidInfo> {
    let still = Experiment { control: Default::default(), ..experiment.clone() };
    Ok(still.build(catalog)?.info().clone())
}

/// Mide ticks por segundo en ventanas de medio segundo.
struct Meter {
    since: Instant,
    tick: u64,
    rate: f64,
}

impl Meter {
    fn new(tick: u64) -> Self {
        Self { since: Instant::now(), tick, rate: 0.0 }
    }

    fn update(&mut self, tick: u64, running: bool) -> f64 {
        if !running {
            *self = Self::new(tick);
            return 0.0;
        }
        let elapsed = self.since.elapsed().as_secs_f64();
        if elapsed >= 0.5 || (self.rate == 0.0 && elapsed > 0.05) {
            self.rate = tick.saturating_sub(self.tick) as f64 / elapsed;
            self.since = Instant::now();
            self.tick = tick;
        }
        self.rate
    }
}

/// Un hilo que falló con el candado tomado no invalida los datos: son solo para mostrar.
fn lock(status: &Mutex<Status>) -> MutexGuard<'_, Status> {
    status.lock().unwrap_or_else(|e| e.into_inner())
}
