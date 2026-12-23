# Estándar de íconos (HeroZaGa Studios)

## App de 1 binario
```text
assets/icons/
├── app/
│   ├── app.ico      # Obligatorio (ícono base y fallback de todos los roles)
│   ├── app.svg      # Opcional (logo vectorial teñido para barra de título personalizada -> fallback: app.ico)
│   ├── title.ico    # Opcional (barra de título nativa de Windows con min/max/cerrar -> fallback: app.ico)
│   ├── bar.ico      # Opcional (barra de tareas / Alt+Tab -> fallback: app.ico)
│   ├── task.ico     # Opcional (Admin. de tareas / recurso ID 1 -> fallback: app.ico)
│   └── tray.ico     # Opcional (bandeja del sistema -> fallback: app.ico)
└── setup/
    ├── setup.ico    # Opcional (instalador Inno Setup -> fallback: app/app.ico)
    └── unins.ico    # Opcional (desinstalador / recurso ID 2 -> fallback: setup.ico -> app.ico)
```

## Workspace multi-binario
```text
assets/icons/<slug>/   # ej. assets/icons/sync/, assets/icons/tools/
├── app.ico            # Obligatorio por binario
└── ...                # Mismos roles opcionales (incluyendo setup.ico y unins.ico)
```

`build.rs` detecta automáticamente qué archivos existen y genera `$OUT_DIR/studio_icons.rs` con la jerarquía de fallback sin necesidad de duplicar archivos `.ico`.
