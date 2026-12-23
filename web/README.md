# Web cursor

One file, no dependencies, all artwork embedded. Open [index.html](index.html) for a demo.

```html
<script src="nazarick.js"></script>
<script>
  Nazarick.mount({ size: 48 }).then(theme => { window.cursorTheme = theme })
</script>
```

The cursor follows the element type and CSS `cursor`. Override it with an attribute:

```html
<div data-nazarick="NWPen">Pen</div>
<div data-nazarick="off">System cursor</div>
```

## Options

| Option | Default | Purpose |
| --- | --- | --- |
| `size` | `44` | Cursor size, 18–160 px |
| `root` | whole page | Element or selector to limit the effect to |
| `trail` | `true` | Movement trail |
| `superTier` | `true` | Grand spell on a long press |
| `spellSize` | `1` | Grand spell scale |
| `light` | `false` | Colours for light backgrounds |
| `role` | `null` | Force one cursor |
| `touch` | `false` | React to touch |
| `reducedMotion` | system setting | Static cursor without effects |
| `nonce` | – | CSP nonce for the injected style |

Change them at any time with `cursorTheme.set({ size: 64 })`. Remove everything with `cursorTheme.destroy()`.

## Cursors

`Arrow` `Hand` `IBeam` `SizeAll` `Wait` `AppStarting` `Help` `Crosshair` `NWPen` `No` `SizeNS` `SizeWE` `SizeNWSE` `SizeNESW` `UpArrow` `Pin` `Person`

With a strict CSP, allow `data:` images.
