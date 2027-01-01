#!/usr/bin/env bash
# Instala el .deb y el .rpm de ../dist en contenedores limpios, prueba la línea de comandos en modo
# simulador, abre la ventana en un X virtual y desinstala. No usa ninguna placa.
set -euo pipefail

repo=$(cd "$(dirname "$0")/../../.." && pwd)
engine=${CONTAINER_ENGINE:-$(command -v podman || command -v docker || true)}
[ -n "$engine" ] || { echo "Hace falta podman o docker." >&2; exit 1; }
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$repo/app/Cargo.toml" | head -n 1)
deb=picbrncraft_${version}-1_amd64.deb
rpm=picbrncraft-${version}-1.x86_64.rpm

check='
    test -f /usr/lib/udev/rules.d/70-picbrncraft.rules
    test -f /usr/share/applications/PicBrnCraft.desktop
    picbrncraft cli help >/dev/null
    printf ":020000000000FE\n:00000001FF\n" > /tmp/p.hex
    PicBrnCraft cli program --sim --chip 16F887 /tmp/p.hex >/dev/null
    timeout 120 xvfb-run -a PicBrnCraft --screenshot /tmp/shot.png
    test -s /tmp/shot.png
'

for image in ${DEB_IMAGES-docker.io/library/ubuntu:22.04 docker.io/library/debian:12 docker.io/library/ubuntu:24.04}; do
    echo "== $image"
    "$engine" run --rm --security-opt label=disable -v "$repo/dist:/dist:ro" "$image" bash -euc "
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -qq
        apt-get install -y -qq /dist/$deb xvfb xauth >/dev/null
        $check
        apt-get remove -y -qq picbrncraft >/dev/null
        test ! -e /usr/bin/PicBrnCraft
    "
    echo "OK $image"
done

for image in ${RPM_IMAGES-docker.io/library/rockylinux:9 docker.io/library/almalinux:8 docker.io/library/fedora:latest}; do
    echo "== $image"
    "$engine" run --rm --security-opt label=disable -v "$repo/dist:/dist:ro" "$image" bash -euc "
        dnf install -y -q /dist/$rpm >/dev/null
        dnf install -y -q xorg-x11-server-Xvfb xorg-x11-xauth which >/dev/null
        $check
        dnf remove -y -q picbrncraft >/dev/null
        test ! -e /usr/bin/PicBrnCraft
    "
    echo "OK $image"
done
