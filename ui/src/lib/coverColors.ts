// The main colours of a track's cover, read from its small cover on a canvas:
// for the glow behind page headers (`Glow.svelte`) and for the Album cover theme.
// How light a colour is shown belongs to whoever shows it, so any cover stays
// readable in any theme.
import { thumbUrl } from "./api";

export interface CoverColor {
  /** OKLCH lightness in the cover, 0 to 1. */
  lightness: number;
  /** OKLCH chroma, 0 (grey) to about 0.3. */
  chroma: number;
  /** OKLCH hue, in degrees. */
  hue: number;
}

/** The cover is scaled down to this many pixels a side before it is read. */
const SIZE = 32;
const HUE_BINS = 24;
/** Below this a pixel is grey: its hue says nothing. */
const GREY = 0.03;
/** Two colours of one cover are at least this far apart. */
const MIN_HUE_GAP = 35;
const MAX_COLORS = 3;
/** A colour weaker than this share of the strongest one is noise. */
const MIN_SHARE = 0.08;

const cache = new Map<string, Promise<CoverColor[] | null>>();

/** A cover's colours, strongest first; empty for a grey cover, `null` when the track has no cover. */
export function coverColors(path: string): Promise<CoverColor[] | null> {
  // By URL: switching covers from the internet changes it.
  const url = thumbUrl(path);
  let found = cache.get(url);
  if (!found) {
    found = read(url);
    cache.set(url, found);
    // A missing cover may be there the next time, so it is not remembered.
    void found.then((colors) => colors === null && cache.delete(url));
  }
  return found;
}

async function read(url: string): Promise<CoverColor[] | null> {
  const image = new Image();
  // The scheme is another origin; without this the canvas could not be read.
  image.crossOrigin = "anonymous";
  image.src = url;
  try {
    await image.decode();
  } catch {
    return null;
  }
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIZE;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return [];
  context.drawImage(image, 0, 0, SIZE, SIZE);
  try {
    return mainColors(context.getImageData(0, 0, SIZE, SIZE).data);
  } catch {
    return [];
  }
}

function mainColors(pixels: Uint8ClampedArray): CoverColor[] {
  const bins = Array.from({ length: HUE_BINS }, () => ({ weight: 0, l: 0, a: 0, b: 0 }));
  for (let i = 0; i < pixels.length; i += 4) {
    const [l, a, b] = oklab(pixels[i], pixels[i + 1], pixels[i + 2]);
    const chroma = Math.hypot(a, b);
    if (chroma < GREY) continue;
    // Vivid, mid-light pixels count most: they are what one remembers of a cover.
    const weight = chroma * (1 - Math.abs(l - 0.6));
    const bin = bins[Math.floor((hueOf(a, b) / 360) * HUE_BINS) % HUE_BINS];
    bin.weight += weight;
    bin.l += l * weight;
    bin.a += a * weight;
    bin.b += b * weight;
  }
  const ranked = bins.filter((bin) => bin.weight > 0).sort((x, y) => y.weight - x.weight);
  const colors: CoverColor[] = [];
  for (const { weight, l, a, b } of ranked) {
    if (weight < ranked[0].weight * MIN_SHARE || colors.length === MAX_COLORS) break;
    const color = { lightness: l / weight, chroma: Math.hypot(a, b) / weight, hue: hueOf(a, b) };
    if (apart(color, colors)) colors.push(color);
  }
  return colors;
}

/** Does this colour's hue differ clearly from all of those? */
function apart(color: CoverColor, others: CoverColor[]): boolean {
  return others.every((c) => hueGap(c.hue, color.hue) >= MIN_HUE_GAP);
}

/** Of several covers' colours, a few that go together: the main one of the first
 *  cover, then the most vivid ones that differ from what is there. */
export function blend(covers: CoverColor[][]): CoverColor[] {
  const all = covers.flat();
  if (all.length === 0) return [];
  const picked = [all[0]];
  for (const color of all.slice(1).sort((a, b) => b.chroma - a.chroma)) {
    if (picked.length === MAX_COLORS) break;
    if (apart(color, picked)) picked.push(color);
  }
  return picked;
}

function hueOf(a: number, b: number): number {
  return ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360;
}

function hueGap(a: number, b: number): number {
  const gap = Math.abs(a - b);
  return Math.min(gap, 360 - gap);
}

/** sRGB bytes to OKLab. */
function oklab(red: number, green: number, blue: number): [number, number, number] {
  const r = linear(red);
  const g = linear(green);
  const b = linear(blue);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function linear(byte: number): number {
  const v = byte / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
}

/** The accent of the Album cover theme: the colour that stands out on the cover (bright and
 *  vivid, not the large dark ground), shown light enough to read on the dark background and
 *  to carry dark text. `null` for a grey cover. */
export function accentOf(colors: CoverColor[] | null): string | null {
  if (!colors || colors.length === 0) return null;
  const bright = (c: CoverColor) => c.chroma * c.lightness;
  const main = colors.reduce((best, c) => (bright(c) > bright(best) ? c : best));
  const chroma = Math.min(0.13, Math.max(0.07, main.chroma));
  return `oklch(0.81 ${chroma.toFixed(3)} ${main.hue.toFixed(1)})`;
}

let accentFor: string | null = null;

/** Give the Album cover theme the accent of this track's cover. Both windows call it on every
 *  track; the other themes do not use it. */
export async function followCover(path: string | null): Promise<void> {
  accentFor = path;
  const accent = path === null ? null : accentOf(await coverColors(path));
  if (accentFor !== path) return;
  const style = document.documentElement.style;
  // Without one, app.css's own starting value is used.
  if (accent === null) style.removeProperty("--cover-accent");
  else style.setProperty("--cover-accent", accent);
}
