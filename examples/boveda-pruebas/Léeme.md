---
title: Léeme
---
# Cómo usar esta bóveda

Cada nota de esta bóveda sirve para probar un punto de los niveles 3 y 4 del plan de la 1.6.0 (lo que falta, en `docs/pendiente.md`). Abre las notas en el orden de abajo. El tema y el script de carga están junto a esta carpeta, en `examples/`.

## Nivel 3

1. **Propiedades**: [[Proyectos/Alfa]] tiene texto, número, fecha, casilla, lista y enlace. Edita cada una. Paleta › «Propiedades de la bóveda»: renombra `estado` y luego deshazlo.
2. **Menciones sin enlazar**: abre [[Proyectos/Alfa]] › «Buscar menciones sin enlazar». Salen [[Reunión de enero]] e [[Ideas sueltas]] (que dice «alfa» en minúsculas y «Proyecto A», su alias). Pulsa «Enlazar».
3. **Notas parecidas**: abre [[Jardinería/Tomates]] › «Ver notas parecidas». Deben salir [[Jardinería/Riego]] y [[Jardinería/Huerto en balcón]], no las de trabajo.
4. **Diario continuo**: paleta › «Diario continuo». Hay 10 días, del 10 al 19 de diciembre de 2026, en `Diario/`.
5. **Espacios de trabajo**: abre dos notas en paneles divididos y guarda el espacio desde la paleta. Cambia a otro y vuelve.
6. **Visor web**: pulsa los enlaces de [[Enlaces web]].
7. **Temas**: copia `tema-prueba.json` (junto a esta bóveda) en la carpeta `temas/` de los datos de la app y elígelo en Configuración › Apariencia.
8. **Instantáneas**: escribe en [[Borrador]], espera unos minutos y vuelve a escribir. Menú de la nota › «Historial de la nota»: restaura la primera versión.

## Nivel 4

1. **Fórmulas**: [[Fórmulas]]. Exporta a PDF y comprueba que salen igual.
2. **Referencias de bloque**: [[Citas]] enlaza e incrusta párrafos de [[Fuente de citas]].
3. **Bases: tabla**: abre `Tareas.base`. Edita una celda de `estado`, una fecha y la casilla `urgente`.
4. **Relaciones**: la columna «Estado del proyecto» de `Tareas.base` lee el `estado` de [[Proyectos/Alfa]] y [[Proyectos/Beta]]. Cámbialo en el proyecto, dentro de la app y desde otro editor.
5. **Consultas vivas**: [[Consultas]] tiene tres consultas. Cambia el estado de una tarea y mira cómo entra o sale.
6. **Tipos**: [[Ana]] y [[Bruno]] llevan `#persona`. Ana tiene los campos sin rellenar, en gris. Paleta › «Abrir la Base de un tipo» › persona.
7. **Kanban, tarjetas y calendario**: las otras vistas de `Tareas.base`. Mueve tarjetas del kanban. `Carga.base` sirve para la carga grande (ver abajo).
8. **JSON Canvas**: abre `Obsidian.canvas`: la app crea a su lado `Obsidian.ycanvas`, que es donde guarda los cambios. Paleta › «Exportar tablero a JSON Canvas» y abre el resultado en Obsidian.
9. **Notas, PDFs y webs en tableros**: el tablero ya trae una nota, un PDF (`adjuntos/folleto.pdf`) y una web. Doble clic con la flecha los abre. Añade más desde la paleta.
10. **De tablero a nota**: selecciona tarjetas › ⋯ › «Editar selección» › «Crear nota con la selección».
11. **Captura rápida**: ⌃⌥Espacio desde otro programa. Lo apuntado va a `Diario/2026-12-19.md` (si hoy es ese día) o a [[Bandeja de entrada]].

## Vista avanzada

Actívala en Configuración › Apariencia › «Vista avanzada». Se cambia al momento, sin reiniciar.

1. **Todas las bóvedas**: salen juntas en la barra lateral; un clic cambia de bóveda. Clic derecho › «Nombre e icono» les pone un emoji y otro nombre.
2. **Lista de notas**: al lado, de la más reciente a la más antigua. Escribe `- [ ] una tarea` y `- [x] otra` en [[Borrador]]: su fila enseña el círculo de tareas hechas.
3. **Estados**: bajo el título de [[Ana]], «Poner estado». En la barra lateral, «Estados» cuenta las notas de cada uno; pulsa uno, y luego una etiqueta, para filtrar con los dos.
4. **Plantillas**: menú de [[Reunión de enero]] › «Convertir en plantilla». Después, la flecha de «Nueva» la ofrece, y la nota nueva va a la carpeta que se está viendo.
5. **Agentes**: conecta un asistente de IA por MCP (Configuración › Inteligencia artificial) y pídele que edite una nota. Abre «Agentes», bajo las etiquetas: sale conectado y con su cambio. Pulsa el cambio para ver la línea resaltada.
6. **Arrastrar a otra app**: arrastra una nota de la lista fuera de la ventana y suéltala en un asistente, una terminal o el Finder (macOS y Wayland).

## Carga grande

Para probar la memoria con muchas notas, ejecuta `bash crear-carga.sh` junto a esta bóveda: crea 1 000 tareas en `Carga/T` y 50 proyectos en `Carga/P`, que lee `Carga.base`.
