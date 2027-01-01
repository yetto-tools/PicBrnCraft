#!/usr/bin/env bash
# Compila PicBrnCraft y genera el .deb, el .rpm y el .tar.gz en ../dist, con podman o docker.
# Se compila en AlmaLinux 8 (glibc 2.28) para que el binario sirva también en distribuciones viejas.
set -euo pipefail

BUILDER=docker.io/library/almalinux:8
NFPM=docker.io/goreleaser/nfpm:v2.49.2

app=$(cd "$(dirname "$0")/../.." && pwd)
repo=$(dirname "$app")
out=$repo/dist
engine=${CONTAINER_ENGINE:-$(command -v podman || command -v docker || true)}
[ -n "$engine" ] || { echo "Hace falta podman o docker." >&2; exit 1; }
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$app/Cargo.toml" | head -n 1)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/stage" "$work/pkg" "$out"

# label=disable: permite montar carpetas en equipos con SELinux sin cambiarles las etiquetas.
run=("$engine" run --rm --security-opt label=disable)

echo "== Compilando PicBrnCraft $version"
"${run[@]}" -v "$repo:/src:ro" -v "$work/stage:/stage" -v picbrncraft-cache:/cache "$BUILDER" bash -euc '
    dnf install -y -q gcc git pkgconf-pkg-config systemd-devel >/dev/null
    export CARGO_HOME=/cache/cargo RUSTUP_HOME=/cache/rustup CARGO_TARGET_DIR=/cache/target
    if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
        curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --no-modify-path
    fi
    "$CARGO_HOME/bin/rustup" update stable
    git config --global safe.directory /src
    git config --global core.fileMode false
    git config --global core.autocrlf true
    cd /src/app
    "$CARGO_HOME/bin/cargo" build --release --locked
    install -m 0755 "$CARGO_TARGET_DIR/release/PicBrnCraft" /stage/PicBrnCraft
    strip /stage/PicBrnCraft
'

# Archivos de texto sin CR: una copia de trabajo de Windows puede traerlos con CRLF.
for f in 70-picbrncraft.rules PicBrnCraft.desktop io.github.yetto_tools.PicBrnCraft.metainfo.xml postinstall.sh; do
    sed 's/\r$//' "$app/packaging/linux/$f" > "$work/stage/$f"
done
sed 's/\r$//' "$repo/LICENSE" > "$work/stage/LICENSE"
cp "$app/assets/PicBrnCraft.png" "$work/stage/picbrncraft.png"
sed 's/\r$//' "$app/packaging/linux/nfpm.yaml" > "$work/nfpm.yaml"

echo "== Empaquetando"
for format in deb rpm; do
    "${run[@]}" -v "$work:/work" -w /work -e VERSION="$version" "$NFPM" package -f nfpm.yaml -p "$format" -t pkg/
done
tar -czf "$work/pkg/PicBrnCraft-$version-linux-x86_64.tar.gz" -C "$work/stage" PicBrnCraft 70-picbrncraft.rules
cp "$work"/pkg/* "$out/"
(cd "$out" && ls -l -- *.deb *.rpm *.tar.gz)
