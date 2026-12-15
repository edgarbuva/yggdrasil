# Marca

[← Documentación](README.md)

| | Archivo | Uso |
| :---: | --- | --- |
| <img src="../assets/brand/logo.png" width="96" alt=""> | [`logo.png`](../assets/brand/logo.png) | Logo detallado. Portadas y tamaños desde 96 px. |
| <img src="../assets/brand/logo-simple.png" width="64" alt=""> | [`logo-simple.png`](../assets/brand/logo-simple.png) | Logo simplificado. Interfaz y tamaños pequeños. |
| <img src="../assets/brand/icon-256.png" width="64" alt=""> | [`icon.png`](../assets/brand/icon.png) | Icono de la aplicación en el sistema. |

`logo-home.png` es el logo simplificado al tamaño de la portada de la aplicación. `icon-256.png` e `icon.ico` son el icono para Linux y Windows. El de macOS se genera al empaquetar.

Si cambian los originales, regenera todos los tamaños en Windows:

```powershell
.\scripts\build-icons.ps1 -Detailed logo.png -Simple simple.png -Icon icono.png
```
