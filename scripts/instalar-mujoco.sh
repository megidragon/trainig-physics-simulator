#!/usr/bin/env bash
# Descarga la versión oficial de MuJoCo (Apache-2.0) en vendor/mujoco y verifica su suma SHA-256.
# En Windows se ejecuta con Git Bash, que se instala junto con Git.
set -euo pipefail

VERSION=4.2.0
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    ARCHIVO="mujoco-${VERSION}-linux-x86_64.tar.gz"
    SHA256=dcee29be206ff8a6505e976c92276943eefc5b7dc74a5ff3cd2522ef03df3152
    ;;
  MINGW64*-x86_64 | MSYS*-x86_64)
    ARCHIVO="mujoco-${VERSION}-windows-x86_64.zip"
    SHA256=3e423ba77687a34cdca54d25db443542708c746a46373e7e0673006c699872ff
    ;;
  *)
    echo "Este sistema todavía no está admitido: $(uname -sm). Funciona en Linux y Windows de 64 bits" >&2
    exit 1
    ;;
esac
URL="https://github.com/google-deepmind/mujoco/releases/download/${VERSION}/${ARCHIVO}"

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESTINO="${RAIZ}/vendor/mujoco"

if [[ -f "${DESTINO}/VERSION" && "$(cat "${DESTINO}/VERSION")" == "${VERSION}" ]]; then
  echo "MuJoCo ${VERSION} ya está instalado en ${DESTINO}"
  exit 0
fi

TEMPORAL="$(mktemp -d)"
trap 'rm -rf "${TEMPORAL}"' EXIT

echo "Descargando MuJoCo ${VERSION} (hasta 29 MB)..."
curl --fail --location --silent --show-error --output "${TEMPORAL}/${ARCHIVO}" "${URL}"
echo "${SHA256}  ${TEMPORAL}/${ARCHIVO}" | sha256sum --check --quiet

mkdir -p "${DESTINO}/lib"
if [[ "${ARCHIVO}" == *.zip ]]; then
  ORIGEN="${TEMPORAL}/mujoco"
  # Trae las rutas con barras invertidas: unzip lo entiende, pero avisa con un código 1.
  unzip -qq "${TEMPORAL}/${ARCHIVO}" -d "${ORIGEN}" 2>/dev/null || [[ $? -eq 1 ]]
  cp "${ORIGEN}/lib/mujoco.lib" "${ORIGEN}/bin/mujoco.dll" "${DESTINO}/lib/"
else
  tar -xzf "${TEMPORAL}/${ARCHIVO}" -C "${TEMPORAL}"
  ORIGEN="${TEMPORAL}/mujoco-${VERSION}"
  cp -P "${ORIGEN}/lib/"libmujoco.so* "${DESTINO}/lib/"
fi
cp -r "${ORIGEN}/include" "${DESTINO}/"
cp "${ORIGEN}/LICENSE" "${ORIGEN}/"THIRD_PARTY_NOTICES* "${DESTINO}/"
echo "${VERSION}" > "${DESTINO}/VERSION"
echo "MuJoCo ${VERSION} instalado en ${DESTINO}"
