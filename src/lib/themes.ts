/**
 * Colour themes. Each palette sets the CSS variables in routes/layout.css on
 * <html>; the rest (hover wash, frame lines, the grid) is mixed from them there.
 * Palettes and the contrast pick come from memeity's themes.ts.
 *
 * The computed variables are also kept in localStorage, so app.html can paint
 * the window in the right theme before any script loads.
 */

type Palette = {
  dark: boolean;
  bg: string;
  /** Cards and popovers: a step away from `bg`. */
  card: string;
  /** Quiet fills. */
  muted: string;
  border: string;
  fg: string;
  mutedFg: string;
  accent: string;
  red: string;
};

export type Theme = { id: string; name: string; palette: Palette };

const stelle = { bg: "#0c0c0f", card: "#141419", muted: "#1b1b22", border: "#26262e", fg: "#ededf0", mutedFg: "#a0a0aa", red: "#f2555a" };

export const THEMES: Theme[] = [
  { id: "stellar", name: "Stellar", palette: { dark: true, ...stelle, accent: "#a58dca" } },
  { id: "mono", name: "Mono", palette: { dark: true, ...stelle, accent: "#ededf0" } },

  {
    id: "catppuccin", name: "Catppuccin",
    palette: { dark: true, bg: "#1e1e2e", card: "#181825", muted: "#181825", border: "#313244", fg: "#cdd6f4", mutedFg: "#a6adc8", accent: "#cba6f7", red: "#f38ba8" },
  },

  {
    id: "dracula", name: "Dracula",
    palette: { dark: true, bg: "#282a36", card: "#21222c", muted: "#21222c", border: "#44475a", fg: "#f8f8f2", mutedFg: "#9aa3c6", accent: "#bd93f9", red: "#ff5555" },
  },

  {
    id: "everforest", name: "Everforest",
    palette: { dark: true, bg: "#2d353b", card: "#232a2e", muted: "#232a2e", border: "#3d484d", fg: "#d3c6aa", mutedFg: "#9da9a0", accent: "#a7c080", red: "#e67e80" },
  },

  {
    id: "gruvbox", name: "Gruvbox",
    palette: { dark: true, bg: "#282828", card: "#1d2021", muted: "#1d2021", border: "#3c3836", fg: "#ebdbb2", mutedFg: "#a89984", accent: "#fe8019", red: "#fb4934" },
  },

  {
    id: "kanagawa", name: "Kanagawa",
    palette: { dark: true, bg: "#1f1f28", card: "#16161d", muted: "#2a2a37", border: "#363646", fg: "#dcd7ba", mutedFg: "#a6a69c", accent: "#7e9cd8", red: "#e46876" },
  },

  {
    id: "monokai", name: "Monokai",
    palette: { dark: true, bg: "#272822", card: "#2d2e27", muted: "#3e3d32", border: "#49483e", fg: "#f8f8f2", mutedFg: "#cfcfc2", accent: "#a6e22e", red: "#f92672" },
  },

  {
    id: "night-owl", name: "Night Owl",
    palette: { dark: true, bg: "#011627", card: "#0b2942", muted: "#0b253a", border: "#2c4a63", fg: "#d6deeb", mutedFg: "#a1b4c7", accent: "#82aaff", red: "#ef5350" },
  },

  {
    id: "nord", name: "Nord",
    palette: { dark: true, bg: "#2e3440", card: "#292e39", muted: "#292e39", border: "#3b4252", fg: "#eceff4", mutedFg: "#a3abba", accent: "#88c0d0", red: "#bf616a" },
  },

  {
    id: "omni", name: "Omni",
    palette: { dark: true, bg: "#191622", card: "#13111b", muted: "#201b2d", border: "#41414d", fg: "#e1e1e6", mutedFg: "#a99fca", accent: "#ff79c6", red: "#e96379" },
  },

  {
    id: "one-dark", name: "One Dark",
    palette: { dark: true, bg: "#282c34", card: "#21252b", muted: "#21252b", border: "#3e4451", fg: "#abb2bf", mutedFg: "#7f848e", accent: "#61afef", red: "#e06c75" },
  },

  {
    id: "rose-pine", name: "Rosé Pine",
    palette: { dark: true, bg: "#191724", card: "#1f1d2e", muted: "#26233a", border: "#403d52", fg: "#e0def4", mutedFg: "#908caa", accent: "#ebbcba", red: "#eb6f92" },
  },

  {
    id: "solarized", name: "Solarized",
    palette: { dark: true, bg: "#002b36", card: "#00252f", muted: "#073642", border: "#244651", fg: "#93a1a1", mutedFg: "#839496", accent: "#268bd2", red: "#dc322f" },
  },

  {
    id: "tokyo-night", name: "Tokyo Night",
    palette: { dark: true, bg: "#1a1b26", card: "#16161e", muted: "#16161e", border: "#292e42", fg: "#c0caf5", mutedFg: "#737aa2", accent: "#7aa2f7", red: "#f7768e" },
  },
];

export const themeById = (id: string | null | undefined) => THEMES.find((t) => t.id === id) ?? THEMES[0];

/** WCAG relative luminance of a #rrggbb colour. */
function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const contrast = (a: string, b: string) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

/** The CSS variables for a palette. */
function vars(p: Palette): Record<string, string> {
  return {
    "--background": p.bg,
    "--card": p.card,
    "--muted": p.muted,
    "--border": p.border,
    "--foreground": p.fg,
    "--muted-foreground": p.mutedFg,
    "--faint": `color-mix(in srgb, ${p.mutedFg} 60%, ${p.bg})`,
    "--primary": p.accent,
    // whichever of the background or text reads better on the accent
    "--primary-foreground": contrast(p.accent, p.bg) >= contrast(p.accent, p.fg) ? p.bg : p.fg,
    "--accent-bright": `color-mix(in srgb, ${p.accent} 70%, ${p.dark ? "#ffffff" : "#000000"})`,
    "--destructive": p.red,
  };
}

export function currentTheme(): string {
  return document.documentElement.dataset.theme ?? "stellar";
}

export function applyTheme(id: string) {
  const theme = themeById(id);
  const root = document.documentElement;
  const v = vars(theme.palette);
  for (const [k, val] of Object.entries(v)) root.style.setProperty(k, val);
  root.dataset.theme = theme.id;
  root.classList.toggle("dark", theme.palette.dark);
  try {
    localStorage.setItem("theme", JSON.stringify({ id: theme.id, dark: theme.palette.dark, vars: v }));
  } catch {
    // private mode etc.: it paints Stellar for a moment
  }
}
