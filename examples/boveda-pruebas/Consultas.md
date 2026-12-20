Tareas pendientes:

```consulta
file.inFolder("Tareas")
estado == "pendiente"
```

Tareas de proyectos activos, con columnas:

```consulta
filters:
  and:
    - file.inFolder("Tareas")
    - proyecto.estado == "activo"
views:
  - type: table
    order: [file.name, estado, fecha]
```

Personas:

```consulta
file.hasTag("persona")
```
