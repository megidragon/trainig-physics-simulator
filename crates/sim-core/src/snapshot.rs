use std::{
    fs::File,
    io::{BufReader, Read, Write},
    path::Path,
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"SIMESTAD";
const FORMAT: u32 = 1;
const MAX_HEADER: usize = 64 << 20;

/// Estado completo de una simulación en un instante.
///
/// Formato del archivo: `SIMESTAD`, versión, largo del encabezado, encabezado JSON,
/// secciones binarias y CRC-32 de todo lo anterior. Los enteros van en little-endian.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub tick: u64,
    pub seed: u64,
    pub dt: f64,
    /// Datos de quien guarda, que el núcleo no interpreta.
    pub meta: String,
    /// `modelo`, `base`, una `capa.<nombre>` por cada capa activa, `control`, si recuerda
    /// algo, e `intentos`, si la tarea se repite.
    pub sections: Vec<(String, Vec<u8>)>,
}

/// Encabezado, que se puede leer sin cargar el estado entero.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotHeader {
    pub tick: u64,
    pub seed: u64,
    pub dt: f64,
    pub meta: String,
    sections: Vec<(String, u64)>,
}

impl Snapshot {
    pub fn section(&self, name: &str) -> Result<&[u8]> {
        self.sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, data)| data.as_slice())
            .with_context(|| format!("el estado no contiene la sección {name}"))
    }

    /// Escribe en un archivo temporal y lo renombra: un corte a mitad de camino no
    /// deja un estado dañado ni pisa el anterior.
    pub fn write(&self, path: &Path) -> Result<()> {
        let header = serde_json::to_vec(&SnapshotHeader {
            tick: self.tick,
            seed: self.seed,
            dt: self.dt,
            meta: self.meta.clone(),
            sections: self.sections.iter().map(|(n, d)| (n.clone(), d.len() as u64)).collect(),
        })?;
        let mut bytes = Vec::with_capacity(
            header.len() + 32 + self.sections.iter().map(|(_, d)| d.len()).sum::<usize>(),
        );
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&FORMAT.to_le_bytes());
        bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&header);
        for (_, data) in &self.sections {
            bytes.extend_from_slice(data);
        }
        bytes.extend_from_slice(&crc32fast::hash(&bytes).to_le_bytes());

        let temporary = path.with_extension("tmp");
        let result = File::create(&temporary)
            .and_then(|mut f| f.write_all(&bytes).and_then(|()| f.sync_all()))
            .and_then(|()| std::fs::rename(&temporary, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result.with_context(|| format!("no se pudo guardar {}", path.display()))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let bytes =
            std::fs::read(path).with_context(|| format!("no se pudo leer {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("estado inválido: {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let (header, start) = parse_header(&mut &bytes[..])?;
        ensure!(bytes.len() >= start + 4, "archivo truncado");
        let (content, crc) = bytes.split_at(bytes.len() - 4);
        ensure!(
            crc32fast::hash(content).to_le_bytes() == crc,
            "la suma de verificación no coincide: el archivo está dañado"
        );
        let mut rest = &content[start..];
        let mut sections = Vec::with_capacity(header.sections.len());
        for (name, len) in header.sections {
            let len = usize::try_from(len)?;
            ensure!(rest.len() >= len, "sección {name} truncada");
            let (data, tail) = rest.split_at(len);
            sections.push((name, data.to_vec()));
            rest = tail;
        }
        ensure!(rest.is_empty(), "sobran datos al final");
        Ok(Self {
            tick: header.tick,
            seed: header.seed,
            dt: header.dt,
            meta: header.meta,
            sections,
        })
    }
}

impl SnapshotHeader {
    pub fn read(path: &Path) -> Result<Self> {
        let mut reader = BufReader::new(File::open(path)?);
        Ok(parse_header(&mut reader)?.0)
    }
}

/// Devuelve el encabezado y la posición donde empiezan las secciones.
fn parse_header(reader: &mut impl Read) -> Result<(SnapshotHeader, usize)> {
    let mut prefix = [0u8; 16];
    reader.read_exact(&mut prefix).context("archivo demasiado corto")?;
    ensure!(&prefix[..8] == MAGIC, "no es un estado del simulador");
    let format = u32::from_le_bytes(prefix[8..12].try_into().unwrap());
    if format != FORMAT {
        bail!("formato {format} no soportado (se esperaba {FORMAT})");
    }
    let len = u32::from_le_bytes(prefix[12..16].try_into().unwrap()) as usize;
    ensure!(len <= MAX_HEADER, "encabezado demasiado grande");
    let mut header = vec![0u8; len];
    reader.read_exact(&mut header).context("encabezado truncado")?;
    Ok((serde_json::from_slice(&header)?, 16 + len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Snapshot {
        Snapshot {
            tick: 42,
            seed: u64::MAX,
            dt: 0.005,
            meta: "{\"nombre\":\"ñandú\"}".into(),
            sections: vec![("a".into(), vec![1, 2, 3]), ("vacía".into(), vec![])],
        }
    }

    #[test]
    fn round_trip_and_header() {
        let path = std::env::temp_dir().join(format!("simestad-{}.bin", std::process::id()));
        sample().write(&path).unwrap();
        let (read, header) = (Snapshot::read(&path), SnapshotHeader::read(&path));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read.unwrap(), sample());
        assert_eq!(header.unwrap().tick, 42);
    }

    #[test]
    fn detects_any_damage() {
        let path = std::env::temp_dir().join(format!("simestad-d-{}.bin", std::process::id()));
        sample().write(&path).unwrap();
        let good = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x10;
            assert!(Snapshot::parse(&bad).is_err(), "no detectó el cambio en el byte {i}");
            assert!(Snapshot::parse(&good[..i]).is_err(), "no detectó el corte en {i}");
        }
    }
}
