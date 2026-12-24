# Marca

[← Documentación](README.md)

| | Archivo | Uso |
| :---: | --- | --- |
| <img src="../assets/brand/logo.png" width="96" alt=""> | [`logo.png`](../assets/brand/logo.png) | Logo detallado. Portadas y tamaños desde 96 px. |
| <img src="../assets/brand/logo-simple.png" width="64" alt=""> | [`logo-simple.png`](../assets/brand/logo-simple.png) | Logo simplificado. Interfaz y tamaños pequeños. |
| <img src="../assets/brand/icon-256.png" width="64" alt=""> | [`icon.png`](../assets/brand/icon.png) | Icono de la aplicación en el sistema. |
| <img src="images/social.png" width="96" alt=""> | [`social.png`](images/social.png) | Imagen de 1280×640 que GitHub enseña al compartir el enlace. Se sube en Settings › General › Social preview. |

`logo-home.png` es el logo simplificado al tamaño de la portada de la aplicación. `icon-256.png` e `icon.ico` son el icono para Linux y Windows. El de macOS se genera al empaquetar.

Si cambian los originales, regenera todos los tamaños en Windows:

```powershell
.\scripts\build-icons.ps1 -Detailed logo.png -Simple simple.png -Icon icono.png
```

El nombre, el logo y el icono no entran en la licencia Apache 2.0 del código: solo se pueden usar para decir de dónde procede el software.
