# Themes

Turn on **ClientTheme** in Jisr Settings → Plugins, then restart Discord once. A **Theme** page appears beside Plugins.

- **Create Theme** makes a theme that works as it is and opens it in your editor. Save the file and Discord changes within a second.
- The other buttons find element names, add a theme from a link, add one from a file or ZIP, and open the themes folder: `%APPDATA%\Jisr\themes` on Windows, `~/.config/jisr/themes` on Linux. Any `.css` file put there is listed.
- One theme is on at a time. With none on, the colors picked in ClientTheme's own settings show.

Discord Phoenix is not a web page, so Jisr reads the CSS and changes Discord itself. That sets what a theme can do.

## Colors

```css
:root {
   --bg-primary: #17171c;
   --accent: #e5484d;
   --text-1: #f5f5f7;
}
.theme-light { --bg-primary: #f7f3ee; --text-1: #1c1c1f; }
```

| Variable | Changes |
|---|---|
| `--bg-tertiary`, `--bg-secondary`, `--bg-primary`, `--bg-elevated` | Backgrounds, from the furthest back to what floats on top. The ones you leave out are worked out from the others |
| `--accent` | Buttons, links and mentions |
| `--text-1`, `--text-3` | Text, and quiet text |
| `--ui-border-color` | Lines between things |
| `--radius-scale` | Roundness, from `0` (square) to `2.5` |

Discord's own color names work too, such as `--background-base-low`, and so do the common older ones: `--background-primary`, `--text-normal`, `--brand-experiment`.

## Single elements

On Linux these do nothing yet: Jisr does not find where this Phoenix draws them. Colors, roundness and fonts are separate from this.

```css
#sidebar-nav { border-radius: 16px; background: #00000040; }
#sidebar-nav:hover { background: #00000060; }
```

Press the eye on the Theme page, open the parts of Discord you want to change, then press it again. Their names are saved to `elements.txt` beside your themes.

Colors, borders, corners, padding, margins, sizes, `gap`, `opacity`, `display: none`, `::before` and `::after` work. Classes such as `.sidebar_abc`, `@import`, `calc()`, animations and background images do not. The whole list is in [Sunbird's guide](https://github.com/sunbird-tools/sunbird/blob/main/docs/element-rules.md).

A theme written for Vencord or BetterDiscord keeps its colors here if it sets them in `:root`. Its rules for classes do nothing.

## Fonts

```css
@font-face { font-family: "gg sans"; src: local("Segoe UI"); }
```

A font file beside the theme works as well: `src: url("fonts/Mine.ttf")`.

## Settings

Lines in the comment at the top become settings behind the cog wheel, read as `var(--param-name)`:

```css
/**
 * @name My Theme
 * @param accent color #e5484d Buttons and links
 * @param round number 1 0..2 Roundness
 * @param compact switch off Compact
 */
```
