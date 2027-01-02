<div align="center">

<br/>

<img src="assets/github/Github@4x.png" alt="Typst Studio icon" width="168" />

# Typst Studio

### Editor nativo de Typst en tiempo real con compilador embebido y vista previa vectorial

<br/>

[![Release](https://img.shields.io/github/v/release/Frankie-Devs/Typst-Studio?style=for-the-badge&label=Versi%C3%B3n&color=6366F1&labelColor=0d1117)](https://github.com/Frankie-Devs/Typst-Studio/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/Frankie-Devs/Typst-Studio/release.yml?branch=main&style=for-the-badge&label=Release&labelColor=0d1117)](https://github.com/Frankie-Devs/Typst-Studio/actions/workflows/release.yml)
[![Descargas](https://img.shields.io/github/downloads/Frankie-Devs/Typst-Studio/total?style=for-the-badge&label=Descargas&color=4F46E5&labelColor=0d1117)](https://github.com/Frankie-Devs/Typst-Studio/releases)
[![Windows](https://img.shields.io/badge/Windows-10%2F11-0078D6?style=for-the-badge&labelColor=0d1117)](https://github.com/Frankie-Devs/Typst-Studio/releases/latest)
[![Licencia](https://img.shields.io/badge/Licencia-GPL--3.0-blue?style=for-the-badge&labelColor=0d1117)](LICENSE)

<br/>

[**Características**](#caracteristicas) · [**Descarga**](#descarga) · [**Compilación**](#compilacion) · [**Releases**](#releases) · [**Licencia**](#licencia)

<br/>

</div>

> [!NOTE]
> Typst Studio compila documentos 100% en local mediante el motor Typst 0.15 embebido (sin necesidad de servidor externo ni cuenta en la nube) y soporta paquetes `@preview` de Typst Universe bajo demanda.

---

<div align="center">

<h1><a id="caracteristicas"></a>Características</h1>

<table>
  <tr>
    <td width="50%" valign="top">

#### Editor y Compilación en Vivo
- **Motor Typst 0.15 embebido** — compilación instantánea en hilo dedicado con diagnósticos en línea y esquema navegable.
- **Vista previa vectorial WebView2** — renderizado SVG nítido con zoom, modo claro/oscuro/invertido y respaldo rasterizado automático.
- **Búsqueda y formato rápido** — buscador `Ctrl+F` centrado en pantalla, transformación de mayúsculas/minúsculas (`Aa` / `AA` / `aa`) y atajos rápidos de sintaxis.

#### Proyectos y Plantillas
- **Gestor de Espacios y proyectos multifichero** — cuentas locales, carpetas, miniaturas y plantillas locales o desde Typst Universe (`@preview`).
- **Control de versiones integrado** — historial tipo Git con ramas, commits y restauración directa desde el panel lateral.

    </td>
    <td width="50%" valign="top">

#### Herramientas y Exportación
- **Exportación directa** — genera documentos en **PDF**, **PNG (300 DPI)** y **SVG** sin dependencias externas.
- **Efectos no destructivos de imagen** — eliminación de fondo blanco (*Multiply*) y marcas de agua por archivo sin alterar el original.
- **Ejecución de scripts Python (`.py`)** — ejecuta scripts auxiliares del proyecto en segundo plano con panel de salida integrado.

#### Actualizaciones Silenciosas
- **Actualizador nativo vía GitHub Releases** — consulta por ID numérico inmutable (`1511630028`) y valida integridad `SHA256SUMS.txt`.
- **Modos configurables** — actualización en segundo plano al cerrar (tipo VS Code), pantalla de progreso al iniciar (tipo Steam) o manual.

    </td>
  </tr>
</table>

</div>

---

<div align="center">

<h1><a id="descarga"></a>Descarga</h1>

<a href="https://github.com/Frankie-Devs/Typst-Studio/releases/latest" target="_blank" rel="noopener noreferrer"><img src="https://cdn.jsdelivr.net/gh/JMcrafter26/badges@main/src/assets/supported/windows/cozy.svg" alt="Disponible en Windows" height="56" /></a>

<br/>

Descarga el instalador **Universal (`windows-setup.exe`)**, el split específico para tu arquitectura (`x64`, `x86`, `arm64`) o la versión **Portable Universal (`windows-portable.zip`)** desde [GitHub Releases](https://github.com/Frankie-Devs/Typst-Studio/releases/latest). Todos los paquetes incluyen verificación en `SHA256SUMS.txt`.

</div>

---

<div align="center">

<h1><a id="compilacion"></a>Compilación</h1>

</div>

### Requisitos
- **Rust** (edición 2024, toolchain `stable` MSVC en Windows).
- **WebView2 Runtime** (incluido en Windows 10/11).
- **Inno Setup 7** (opcional, solo para generar instaladores `.exe` localmente).

### Comandos locales
```powershell
# Validar sin advertencias
cargo clippy --all-targets -- -D warnings

# Ejecutar pruebas
cargo test

# Ejecutar en desarrollo
cargo run

# Compilar release
cargo build --release
```

---

<div align="center">

<h1><a id="releases"></a>Releases y Automatización</h1>

</div>

Este repositorio utiliza `.githooks/post-commit` (`core.hooksPath = .githooks`) para delegar el versionado SemVer, los tags `vX.Y.Z` y la publicación de artefactos a [`.github/workflows/release.yml`](.github/workflows/release.yml), invocando `Frankie-Devs/workflows/.github/workflows/rust-release.yml@main` con:

- **Pipeline resiliente de 4 etapas:** verificación de estado de GitHub Actions → `windows-latest` → `windows-2022` → respaldo en PC local (`[self-hosted, local-builder]`).
- **Empaquetado Windows completo:** instaladores Inno Setup 7 (`x64`, `x86`, `arm64` y `universal`) + Portable Universal (`windows-portable.zip` con un solo `.exe`) + `SHA256SUMS.txt` consolidado.
- **Cero tags huérfanos:** el commit `chore(release): vX.Y.Z [skip ci]`, el tag y la sincronización de `develop` solo se crean si la compilación y los checksums finalizan sin errores.

---

<div align="center">

<h1><a id="licencia"></a>Licencia</h1>

</div>

Copyright © 2027 **Frankie Technologies**.

Este proyecto se distribuye bajo la licencia **GNU General Public License v3.0 (GPL-3.0)**. Consulta el archivo [`LICENSE`](LICENSE) para los términos completos y [`NOTICE`](NOTICE) para las atribuciones de componentes de terceros (incluyendo Typst bajo Apache-2.0).
