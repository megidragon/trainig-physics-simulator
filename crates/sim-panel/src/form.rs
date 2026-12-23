//! Configuración de un experimento antes de iniciarlo.

use egui::{ComboBox, DragValue, Grid, Ui, emath::Numeric};
use sim_lab::{ControlConfig, Experiment, Wind};

use crate::theme;

/// Campo numérico que admite coma decimal.
pub fn number<N: Numeric>(value: &mut N, range: std::ops::RangeInclusive<N>) -> DragValue<'_> {
    DragValue::new(value).range(range).custom_parser(theme::parse)
}

/// `original` es el experimento tal como está en su archivo.
pub fn show(ui: &mut Ui, experiment: &mut Experiment, original: &Experiment, threads: usize) {
    Grid::new("general").num_columns(2).spacing([12.0, 7.0]).show(ui, |ui| {
        let label =
            ui.label("Mundos").on_hover_text("Copias independientes que se simulan a la vez");
        ui.add(number(&mut experiment.mundos, 1..=65_536).speed(0.2)).labelled_by(label.id);
        ui.end_row();

        let label = ui
            .label("Semilla")
            .on_hover_text("La misma semilla repite exactamente la misma simulación");
        ui.add(number(&mut experiment.semilla, 0..=u64::MAX).speed(0.1)).labelled_by(label.id);
        ui.end_row();

        let label = ui.label("Hilos").on_hover_text("No cambian el resultado, solo la velocidad");
        ui.add(number(&mut experiment.hilos, 0..=threads).speed(0.05).custom_formatter(|n, _| {
            if n == 0.0 { format!("todos ({threads})") } else { format!("{n}") }
        }))
        .labelled_by(label.id);
        ui.end_row();

        let label = ui.label("Tick").on_hover_text("Tiempo simulado en cada paso");
        ui.horizontal(|ui| {
            let mut own = experiment.paso.is_some();
            if ui.checkbox(&mut own, "propio").changed() {
                experiment.paso = own.then_some(original.paso.unwrap_or(0.002));
            }
            if let Some(dt) = &mut experiment.paso {
                let mut ms = *dt * 1e3;
                let field = ui.add(number(&mut ms, 0.05..=50.0).speed(0.01).suffix(" ms"));
                if field.labelled_by(label.id).changed() {
                    *dt = ms / 1e3;
                }
            }
        });
        ui.end_row();

        let label = ui.label("Variación").on_hover_text(
            "Cuánto difieren los mundos al empezar: en la postura y en la velocidad",
        );
        ui.horizontal(|ui| {
            let v = &mut experiment.variacion;
            ui.add(number(&mut v.posicion, 0.0..=10.0).speed(0.002).max_decimals(3))
                .labelled_by(label.id)
                .on_hover_text("Postura: radianes o metros");
            ui.add(number(&mut v.velocidad, 0.0..=100.0).speed(0.01).max_decimals(3))
                .labelled_by(label.id)
                .on_hover_text("Velocidad: radianes o metros por segundo");
        });
        ui.end_row();

        let label = ui.label("Control").on_hover_text("Qué mueve los músculos o motores");
        control(ui, label.id, &mut experiment.control, &original.control);
        ui.end_row();
    });

    ui.add_space(8.0);
    ui.strong("Capas");
    ui.add_enabled(false, egui::Checkbox::new(&mut true, "Cuerpos rígidos"))
        .on_disabled_hover_text("Es la base: siempre está activa");
    let mut wind = experiment.capas.viento.is_some();
    if ui.checkbox(&mut wind, "Viento").changed() {
        experiment.capas.viento = wind.then(|| original.capas.viento.unwrap_or_default());
    }
    if let Some(Wind { velocidad, densidad, arrastre }) = &mut experiment.capas.viento {
        ui.indent("viento", |ui| {
            Grid::new("viento").num_columns(2).spacing([12.0, 7.0]).show(ui, |ui| {
                for (value, axis) in velocidad.iter_mut().zip(["x", "y", "z"]) {
                    let label = ui.label(format!("Hacia {axis}"));
                    ui.add(number(value, -100.0..=100.0).speed(0.05).suffix(" m/s"))
                        .labelled_by(label.id);
                    ui.end_row();
                }
                let label =
                    ui.label("Densidad").on_hover_text("La del aire a nivel del mar es 1,204");
                ui.add(number(densidad, 0.0..=2000.0).speed(0.01).suffix(" kg/m³"))
                    .labelled_by(label.id);
                ui.end_row();
                let label = ui.label("Arrastre").on_hover_text("El de una esfera lisa es 0,47");
                ui.add(number(arrastre, 0.0..=5.0).speed(0.005)).labelled_by(label.id);
                ui.end_row();
            });
        });
    }
}

fn control(ui: &mut Ui, label: egui::Id, control: &mut ControlConfig, original: &ControlConfig) {
    ui.vertical(|ui| {
        let name = |c: &ControlConfig| match c {
            ControlConfig::Ninguno => "Ninguno",
            ControlConfig::Senoidal { .. } => "Ritmo fijo",
            ControlConfig::Azar { .. } => "Al azar",
        };
        let same = |a: &ControlConfig, b: &ControlConfig| {
            std::mem::discriminant(a) == std::mem::discriminant(b)
        };
        let combo = ComboBox::from_id_salt("control").selected_text(name(control));
        let shown = combo.show_ui(ui, |ui| {
            let mut options =
                vec![ControlConfig::Ninguno, ControlConfig::Azar { amplitud: 0.5, periodo: 0.1 }];
            // El ritmo depende de cada cuerpo: solo se ofrece si el experimento lo define.
            match options.iter_mut().find(|o| same(o, original)) {
                Some(option) => *option = original.clone(),
                None => options.push(original.clone()),
            }
            for option in options {
                if ui.selectable_label(same(control, &option), name(&option)).clicked() {
                    *control = option;
                }
            }
        });
        shown.response.labelled_by(label);
        match control {
            ControlConfig::Ninguno => {}
            ControlConfig::Senoidal { frecuencia, .. } => {
                ui.add(number(frecuencia, 0.0..=50.0).speed(0.02).suffix(" Hz"))
                    .labelled_by(label)
                    .on_hover_text("Ciclos por segundo");
            }
            ControlConfig::Azar { amplitud, periodo } => {
                ui.horizontal(|ui| {
                    let mut percent = *amplitud * 100.0;
                    if ui
                        .add(number(&mut percent, 0.0..=100.0).speed(0.5).suffix(" %"))
                        .labelled_by(label)
                        .on_hover_text("Fuerza máxima respecto del límite de cada motor")
                        .changed()
                    {
                        *amplitud = percent / 100.0;
                    }
                    ui.add(number(periodo, 0.001..=60.0).speed(0.005).suffix(" s"))
                        .labelled_by(label)
                        .on_hover_text("Cada cuánto cambia la orden");
                });
            }
        }
    });
}
