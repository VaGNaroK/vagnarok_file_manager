#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "Uso: $0 <versao-semver> (ex: 0.1.0-alpha.2 ou v0.1.0-alpha.2)" >&2
  exit 1
fi

RAW_VERSION="$1"
VERSION="${RAW_VERSION#v}"
TAG="v${VERSION}"

if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Erro: versao '${VERSION}' nao segue SemVer valido." >&2
  exit 1
fi

REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "${REPO_ROOT}"

CURRENT_BRANCH="$(git branch --show-current)"
if [[ "${CURRENT_BRANCH}" != "main" ]]; then
  echo "Erro: release deve ser criada a partir da branch 'main' (atual: '${CURRENT_BRANCH:-detached}')." >&2
  exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
  echo "Erro: arvore git contem alteracoes nao commitadas. Faca commit ou stash antes." >&2
  exit 1
fi

if git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null; then
  echo "Erro: a tag '${TAG}' ja existe localmente." >&2
  exit 1
fi

if [[ ! -f "CHANGELOG.md" ]] || ! grep -Eq "^## \[${VERSION}\]" "CHANGELOG.md"; then
  echo "Erro: adicione a secao '## [${VERSION}] - YYYY-MM-DD' no CHANGELOG.md antes de cortar a release." >&2
  exit 1
fi

if [[ ! -f "README.md" ]] || ! grep -Fq "v${VERSION}" "README.md"; then
  echo "Erro: atualize README.md (badge/estagio atual para 'v${VERSION}') antes de cortar a release." >&2
  exit 1
fi

METAINFO="packaging/linux/dev.vagnarok.FileManager.metainfo.xml"
python3 - "${METAINFO}" "${VERSION}" << 'PY'
import re
import sys
import xml.etree.ElementTree as ET

path, expected = sys.argv[1], sys.argv[2]
try:
    root = ET.parse(path).getroot()
except Exception as exc:
    print(f"Erro ao ler {path}: {exc}", file=sys.stderr)
    sys.exit(1)

releases = root.find("releases")
first = releases.find("release") if releases is not None else None
if first is None or first.attrib.get("version") != expected:
    found = first.attrib.get("version") if first is not None else "nenhuma"
    print(
        f"Erro: adicione '<release version=\"{expected}\" date=\"YYYY-MM-DD\">' como a PRIMEIRA tag em {path} (atual no topo: {found}).",
        file=sys.stderr,
    )
    sys.exit(1)
date_val = first.attrib.get("date", "")
if not re.match(r"^\d{4}-\d{2}-\d{2}$", date_val):
    print(f"Erro: atributo date invalido ('{date_val}') no topo de {path}.", file=sys.stderr)
    sys.exit(1)
PY

echo "==> Atualizando versao em Cargo.toml, vagnarok.iss e vagnarok.manifest para ${VERSION}..."
python3 - "${VERSION}" << 'PY'
import re
import sys

new_version = sys.argv[1]
m = re.match(r"^(\d+\.\d+\.\d+)(?:-(.+))?$", new_version)
base_ver, pre = m.group(1), m.group(2)
pre_num = 0
if pre:
    pm = re.search(r"(\d+)$", pre)
    if pm:
        pre_num = min(int(pm.group(1)), 65535)
numeric_version = f"{base_ver}.{pre_num}"

# 1. Cargo.toml
with open("Cargo.toml", "r", encoding="utf-8") as f:
    lines = f.readlines()

in_workspace_pkg = False
updated = False
out = []
for line in lines:
    stripped = line.strip()
    if stripped.startswith("["):
        in_workspace_pkg = stripped == "[workspace.package]"
    elif in_workspace_pkg and not updated and re.match(r'^version\s*=\s*"[^"]+"\s*$', stripped):
        line = re.sub(r'"[^"]+"', f'"{new_version}"', line, count=1)
        updated = True
    out.append(line)

if not updated:
    print("Erro: campo version nao encontrado em [workspace.package] no Cargo.toml.", file=sys.stderr)
    sys.exit(1)

with open("Cargo.toml", "w", encoding="utf-8") as f:
    f.writelines(out)

# 2. packaging/windows/vagnarok.iss
iss_path = "packaging/windows/vagnarok.iss"
with open(iss_path, "r", encoding="utf-8") as f:
    iss = f.read()
iss_new, n1 = re.subn(
    r'(#define\s+AppVersion\s+)"[^"]+"', rf'\g<1>"{new_version}"', iss, count=1
)
iss_new, n2 = re.subn(
    r'(#define\s+NumericVersion\s+)"[^"]+"', rf'\g<1>"{numeric_version}"', iss_new, count=1
)
if n1 != 1 or n2 != 1:
    print(f"Erro: falhou ao atualizar AppVersion/NumericVersion em {iss_path}.", file=sys.stderr)
    sys.exit(1)
with open(iss_path, "w", encoding="utf-8") as f:
    f.write(iss_new)

# 3. crates/fm-app/vagnarok.manifest
man_path = "crates/fm-app/vagnarok.manifest"
with open(man_path, "r", encoding="utf-8") as f:
    man = f.read()
man_new, n3 = re.subn(
    r'(<assemblyIdentity[^>]*\bversion=)"[^"]+"', rf'\g<1>"{numeric_version}"', man, count=1
)
if n3 != 1:
    print(f"Erro: falhou ao atualizar assemblyIdentity version em {man_path}.", file=sys.stderr)
    sys.exit(1)
with open(man_path, "w", encoding="utf-8") as f:
    f.write(man_new)
PY

echo "==> Validando build e testes do workspace (e atualizando Cargo.lock)..."
cargo check --workspace --all-targets
cargo check --locked --workspace --all-targets
cargo test --workspace

echo "==> Criando commit e tag anotada ${TAG}..."
git add Cargo.toml Cargo.lock packaging/windows/vagnarok.iss crates/fm-app/vagnarok.manifest
if ! git diff --cached --quiet; then
  git commit -m "chore(release): prepare ${TAG}"
fi
git tag -a "${TAG}" -m "Release ${TAG}"

echo ""
echo "Release ${TAG} preparada localmente!"
echo "Proximo passo para disparar o workflow de pacotes no GitHub Actions:"
echo "  git push origin main ${TAG}"
