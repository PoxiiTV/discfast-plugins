<div align="center">

# Plugins de DiscFast

**El catálogo de plugins que se instalan desde DiscFast** (Ajustes → Plugins).

</div>

---

## 📦 Qué hay aquí

| Carpeta | Contenido |
|---|---|
| `packages/` | Los plugins propios de DiscFast, con su código |
| `discfast/` | Las fichas de esos plugins y sus iconos |
| `plugins/`, `icons/`, `index.json` | El catálogo que lee DiscFast. **No se edita a mano**: lo genera `scripts/sync.py` |
| `pdk/` | La librería para escribir plugins en Rust |

Cada día, el mini PC ejecuta `python3 scripts/sync.py --push`, que junta los plugins de
Yapfast con los de DiscFast y sube el catálogo si cambió, así que lo nuevo de Yapfast
aparece solo.

## 🧩 Plugins propios

| Plugin | Qué hace |
|---|---|
| ⏱️ **Eliminao** | Mensajes temporales: lo que envías se borra solo cuando pasa el tiempo que eliges |

## ➕ Añadir o actualizar un plugin propio

1. Compila el plugin en `packages/<nombre>` y haz commit de su `plugin.wasm`.
2. Crea o actualiza su ficha en `discfast/plugins/<id>.json` con el commit (`rev`) y el
   SHA-256 del `plugin.wasm` de ese commit, y su icono en `discfast/icons/<id>.webp`
   (128×128, máximo 24 KB).
3. Haz push: la acción rehace el catálogo.

Para probar el catálogo en local: `python scripts/sync.py`.

## ⏰ Sincronización diaria en el mini PC

Necesita `git`, `python3` y permiso para hacer push a este repo (por ejemplo, `gh auth login`).

```bash
git clone https://github.com/PoxiiTV/discfast-plugins.git ~/discfast-plugins
crontab -e
# y añade, para las 5:17 de cada día:
17 5 * * * cd ~/discfast-plugins && python3 scripts/sync.py --push >> ~/discfast-sync.log 2>&1
```

En Windows, lo mismo con el Programador de tareas:
`python scripts\sync.py --push` en la carpeta del repo, una vez al día.

---

<div align="center"><sub>Incluye los plugins del catálogo de <a href="https://github.com/yapfast/plugins">Yapfast</a>, cada uno con su licencia.</sub></div>
