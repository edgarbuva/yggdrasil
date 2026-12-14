#!/usr/bin/env bash
# Bibliotecas para compilar y abrir Yggdrasil en Ubuntu 24.04.
set -euo pipefail
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libfontconfig1-dev libfreetype6-dev \
    libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
    libvulkan1 mesa-vulkan-drivers libglib2.0-bin xdg-utils
