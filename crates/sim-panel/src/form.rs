//! Configuración de un experimento antes de iniciarlo.

use std::{collections::BTreeMap, ops::RangeInclusive};

use egui::{
    Button, Checkbox, ComboBox, DragValue, Grid, Response, RichText, TextEdit, Ui, emath::Numeric,
    vec2,
};
use sim_core::{Param, ParamKind, Params, Spec, Value};
use sim_lab::{Catalog, ControlConfig, Experiment, LayerConfig};

use crate::theme;

/// Campo numérico que admite coma decimal.
pub fn number<N: Numeric>(value: &mut N, range: RangeInclusive<N>) -> DragValue<'_> {
    DragValue::new(value).range(range).custom_parser(theme::parse)
}

/// `original` es el experimento tal como está en su archivo.
///
/// Las capas, los controles y los medidores salen del catálogo: uno nuevo aparece sin tocar este código.
pub fn show(
    ui: &mut Ui,
    experiment: &mut Experiment,
    original: &Experiment,
    catalog: &Catalog,
    threads: usize,
) {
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

        for (name, reach) in &mut experiment.variacion.objetos {
            let label = ui
                .label(format!("Mover {name}"))
                .on_hover_text("Cuántos centímetros se corre, como mucho, cada vez que empieza");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let axes = ["Adelante y atrás, en cm", "A los lados, en cm", "En altura, en cm"];
                for (axis, reach) in axes.into_iter().zip(reach) {
                    let mut cm = *reach * 100.0;
                    let field = number(&mut cm, 0.0..=1000.0).speed(0.05).max_decimals(2);
                    let field = ui.add(field).labelled_by(label.id).on_hover_text(axis);
                    if field.changed() {
                        *reach = cm / 100.0;
                    }
                }
            });
            ui.end_row();
        }

        control(ui, catalog, &mut experiment.control, &original.control);
    });

    ui.add_space(8.0);
    ui.strong("Capas");
    ui.add_enabled(false, Checkbox::new(&mut true, "Cuerpos rígidos"))
        .on_disabled_hover_text("Es la base: siempre está activa");
    for kind in catalog.layers() {
        layers(ui, kind.spec(), &mut experiment.capas, &original.capas);
    }

    // Los que dependen de cada escena solo se ofrecen si el experimento los define.
    let mut meters = catalog.meters().iter().map(|kind| kind.spec()).filter(|spec| {
        spec.defaults().is_some() || original.medidas.iter().any(|(n, m)| m.kind(n) == spec.id)
    });
    if let Some(first) = meters.next() {
        ui.add_space(8.0);
        ui.strong("Medidas");
        for spec in std::iter::once(first).chain(meters) {
            layers(ui, spec, &mut experiment.medidas, &original.medidas);
        }
    }

    // La medida que dice si se logró depende de cada escena.
    if let Some(attempts) = &original.intentos {
        ui.add_space(8.0);
        let mut on = experiment.intentos.is_some();
        let toggle = ui.checkbox(&mut on, "Repetir la tarea");
        if hint(toggle, "Al lograrla o agotarse el tiempo, vuelve a empezar sola").changed() {
            experiment.intentos = on.then(|| attempts.clone());
        }
    }
    let Some(attempts) = &mut experiment.intentos else { return };
    ui.indent("intentos", |ui| {
        Grid::new("intentos").num_columns(2).spacing([12.0, 7.0]).show(ui, |ui| {
            let mut row = |name: &str, help: &str, value: &mut f64, least: f64| {
                let label = ui.label(name).on_hover_text(help);
                ui.add(number(value, least..=1e6).speed(0.1).max_decimals(2).suffix(" s"))
                    .labelled_by(label.id);
                ui.end_row();
            };
            row("Tiempo máximo", "Lo que dura un intento sin éxito", &mut attempts.segundos, 0.1);
            row(
                "Después de lograrla",
                "Lo que sigue, para que un cerebro llegue a sentirlo",
                &mut attempts.tras_lograrlo,
                0.0,
            );
        });
    });
}

fn control(ui: &mut Ui, catalog: &Catalog, control: &mut ControlConfig, original: &ControlConfig) {
    let label = ui.label("Control").on_hover_text("Qué mueve los músculos o motores");
    let spec = catalog.controls().iter().map(|k| k.spec()).find(|s| s.id == control.tipo);
    let shown = ComboBox::from_id_salt("control")
        .selected_text(spec.map_or(control.tipo.as_str(), |s| &s.name))
        .show_ui(ui, |ui| {
            for spec in catalog.controls().iter().map(|k| k.spec()) {
                // Algunos dependen de cada cuerpo y no tienen valores por defecto: solo se
                // ofrecen si el experimento los define.
                let values = match spec.id == original.tipo {
                    true => Some(original.valores.clone()),
                    false => spec.defaults(),
                };
                let Some(valores) = values else { continue };
                let selected = spec.id == control.tipo;
                if hint(ui.selectable_label(selected, &spec.name), &spec.help).clicked()
                    && !selected
                {
                    *control = ControlConfig { tipo: spec.id.clone(), valores };
                }
            }
        });
    shown.response.labelled_by(label.id);
    ui.end_row();
    if let Some(spec) = catalog.controls().iter().map(|k| k.spec()).find(|s| s.id == control.tipo) {
        fields(ui, spec, &mut control.valores);
    }
}

type Layers = BTreeMap<String, LayerConfig>;

/// Las capas o los medidores de un tipo: los del experimento, los agregados aquí o, si no hay ninguno,
/// una casilla para activarla.
fn layers(ui: &mut Ui, spec: &Spec, active: &mut Layers, original: &Layers) {
    let own = |layers: &Layers| -> Vec<String> {
        layers.iter().filter(|(n, l)| l.kind(n) == spec.id).map(|(n, _)| n.clone()).collect()
    };
    let mut names = [own(original), own(active)].concat();
    names.sort();
    names.dedup();
    // Las piezas de un módulo se llaman «autor/modulo:pieza».
    let short = spec.id.rsplit(':').next().unwrap_or(&spec.id);
    let free = |active: &Layers| {
        (1..)
            .map(|n| if n == 1 { short.to_owned() } else { format!("{short}-{n}") })
            .find(|name| !active.contains_key(name) && !original.contains_key(name))
            .expect("la secuencia es infinita")
    };
    let create = |name: &str, valores: Params| LayerConfig {
        usa: (name != spec.id).then(|| spec.id.clone()),
        valores,
    };
    if names.is_empty() {
        names.push(free(active));
    }
    let last = names.iter().rposition(|name| active.contains_key(name));
    for (i, name) in names.iter().enumerate() {
        let title = match name.strip_prefix(short) {
            Some("") => spec.name.clone(),
            Some(rest) if rest.len() > 1 && rest[1..].bytes().all(|b| b.is_ascii_digit()) => {
                format!("{} {}", spec.name, &rest[1..])
            }
            _ => format!("{}: {name}", spec.name),
        };
        let fresh = match original.get(name) {
            Some(layer) => Some(layer.clone()),
            None => spec.defaults().map(|values| create(name, values)),
        };
        let mut on = active.contains_key(name);
        let toggle = ui.add_enabled(on || fresh.is_some(), Checkbox::new(&mut on, title));
        let toggle = toggle.on_disabled_hover_text(
            "Sus valores dependen del cuerpo: se activa en el archivo del experimento",
        );
        if hint(toggle, &spec.help).changed() {
            match fresh {
                Some(layer) if on => _ = active.insert(name.clone(), layer),
                _ => _ = active.remove(name),
            }
        }
        let Some(layer) = active.get_mut(name) else { continue };
        let mut again = false;
        ui.indent(("capa", name), |ui| {
            Grid::new(("capa", name))
                .num_columns(2)
                .spacing([12.0, 7.0])
                .show(ui, |ui| fields(ui, spec, &mut layer.valores));
            again = last == Some(i)
                && ui
                    .add(Button::new("Añadir otra igual").small().min_size(vec2(0.0, 24.0)))
                    .on_hover_text("Suma la misma pieza, con sus propios valores")
                    .clicked();
        });
        if again {
            let valores = layer.valores.clone();
            let name = free(active);
            active.insert(name.clone(), create(&name, valores));
        }
    }
}

/// Un control por parámetro, según su descripción. Va dentro de una cuadrícula de dos
/// columnas.
fn fields(ui: &mut Ui, spec: &Spec, values: &mut Params) {
    for param in &spec.params {
        let Some(value) = values.get_mut(&param.id) else { continue };
        let label = |ui: &mut Ui, text: &str| hint(ui.label(text), &param.help).id;
        let field = |value, range: RangeInclusive<f64>| {
            let field = number(value, range).speed(speed(param));
            if param.unit.is_empty() { field } else { field.suffix(format!(" {}", param.unit)) }
        };
        match (&param.kind, value) {
            (ParamKind::Number { min, max, integer }, Value::Number(n)) => {
                let label = label(ui, &param.name);
                let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
                let mut field = field(n, range);
                if *integer {
                    field = field.fixed_decimals(0);
                }
                ui.add(field).labelled_by(label);
                if *integer {
                    *n = n.round();
                }
            }
            (ParamKind::Vector { len }, Value::List(list)) => {
                for (i, n) in list.iter_mut().enumerate() {
                    let axis = match ["x", "y", "z"].get(i) {
                        Some(axis) if *len <= 3 => (*axis).to_owned(),
                        _ => (i + 1).to_string(),
                    };
                    let label = label(ui, &format!("{} {axis}", param.name));
                    ui.add(field(n, f64::MIN..=f64::MAX)).labelled_by(label);
                    if i + 1 < *len {
                        ui.end_row();
                    }
                }
            }
            (ParamKind::PerActuator, Value::List(list)) => {
                label(ui, &param.name);
                let shown: Vec<_> = list.iter().map(|n| theme::decimal(*n, 2)).collect();
                let text = match list.len() {
                    0 => "cero".to_owned(),
                    1 => shown[0].clone(),
                    n => format!("{n} valores"),
                };
                ui.label(RichText::new(text).color(theme::MUTED)).on_hover_text(format!(
                    "Uno por motor: {}\nSe cambian en el archivo del experimento",
                    if list.is_empty() { "todos en cero".into() } else { shown.join("  ") }
                ));
            }
            (ParamKind::Choice { options }, Value::Text(text)) => {
                let label = label(ui, &param.name);
                let combo = ComboBox::from_id_salt((&spec.id, &param.id)).selected_text(&*text);
                let shown = combo.show_ui(ui, |ui| {
                    for option in options {
                        ui.selectable_value(text, option.clone(), option);
                    }
                });
                shown.response.labelled_by(label);
            }
            (ParamKind::Switch, Value::Switch(on)) => {
                let label = label(ui, &param.name);
                ui.checkbox(on, "").labelled_by(label);
            }
            (ParamKind::Text | ParamKind::File, Value::Text(text)) => {
                let label = label(ui, &param.name);
                let field = ui.add(TextEdit::singleline(text).desired_width(150.0));
                // Una ruta larga no entra en el campo.
                field.labelled_by(label).on_hover_text(text.as_str());
            }
            // Un valor de otro tipo no pasa la lectura del experimento.
            _ => continue,
        }
        ui.end_row();
    }
}

/// Cuánto cambia el valor por cada punto que se arrastra, acorde a su magnitud.
fn speed(param: &Param) -> f64 {
    let size = match &param.default {
        Some(Value::Number(n)) => n.abs(),
        Some(Value::List(list)) => list.iter().fold(0.0, |max, n| n.abs().max(max)),
        _ => 0.0,
    };
    0.02 * if size > 0.0 { size } else { 2.5 }
}

fn hint(response: Response, text: &str) -> Response {
    if text.is_empty() { response } else { response.on_hover_text(text) }
}
