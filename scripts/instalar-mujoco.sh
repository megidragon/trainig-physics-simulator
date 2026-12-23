#!/usr/bin/env bash
# Descarga la versión oficial de MuJoCo (Apache-2.0) en vendor/mujoco y verifica su suma SHA-256.
set -euo pipefail

VERSION=4.2.0
SHA256=dcee29be206ff8a6505e976c92276943eefc5b7dc74a5ff3cd2522ef03df3152
ARCHIVO="mujoco-${VERSION}-linux-x86_64.tar.gz"
URL="https://github.com/google-deepmind/mujoco/releases/download/${VERSION}/${ARCHIVO}"

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESTINO="${RAIZ}/vendor/mujoco"

if [[ -f "${DESTINO}/VERSION" && "$(cat "${DESTINO}/VERSION")" == "${VERSION}" ]]; then
  echo "MuJoCo ${VERSION} ya está instalado en ${DESTINO}"
  exit 0
fi

TEMPORAL="$(mktemp -d)"
trap 'rm -rf "${TEMPORAL}"' EXIT

echo "Descargando MuJoCo ${VERSION} (28 MB)..."
curl --fail --location --silent --show-error --output "${TEMPORAL}/${ARCHIVO}" "${URL}"
echo "${SHA256}  ${TEMPORAL}/${ARCHIVO}" | sha256sum --check --quiet

tar -xzf "${TEMPORAL}/${ARCHIVO}" -C "${TEMPORAL}"
ORIGEN="${TEMPORAL}/mujoco-${VERSION}"
mkdir -p "${DESTINO}/lib"
cp -r "${ORIGEN}/include" "${DESTINO}/"
cp -P "${ORIGEN}/lib/"libmujoco.so* "${DESTINO}/lib/"
cp "${ORIGEN}/LICENSE" "${ORIGEN}/THIRD_PARTY_NOTICES" "${DESTINO}/"
echo "${VERSION}" > "${DESTINO}/VERSION"
echo "MuJoCo ${VERSION} instalado en ${DESTINO}"
