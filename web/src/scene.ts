export const LAYERS = [
  "phase",
  "los",
  "sigma",
  "coherence",
  "height",
  "velocity",
  "velocity_ci95",
  "used",
  "misfit",
] as const;
export type LayerName = (typeof LAYERS)[number];
export type Lang = "es" | "en";
export type Mode = "rings" | "mm";

export interface Manifest {
  /** 1 compares two dates; 2 is a time series. */
  version: 1 | 2;
  /** Series only: days since the first date, and each date's 1σ floor in mm. */
  days?: number[];
  sigma_date?: number[];
  component?: "los";
  series?: { dtype: "i16"; scale: number; tile: number };
  kind: "synthetic" | "observed";
  title: Record<Lang, string>;
  width: number;
  height: number;
  pixel_m: number;
  wavelength_m: number;
  dates: string[];
  validation: "none" | "gps" | "gps+geologist";
  attribution: string[];
  /** Area whose movement is taken as zero. */
  reference: { x: number; y: number; radius_m: number } | null;
  layers: Partial<Record<LayerName, { file: string; dtype: "i16" | "u16" | "u8"; scale: number; offset: number }>>;
}

export interface Reading {
  los: number;
  sigma: number;
  coherence: number;
  height: number;
  velocity: number;
  ci95: number;
  /** Series only: mm per date at this pixel, NaN where missing. */
  series?: number[] | undefined;
}

/** `id` numbers the loads: what belongs to an earlier one is dropped on both sides. */
export type Request = { id: number } & (
  | { type: "load"; url: string; mode: Mode }
  | { type: "mode"; mode: Mode }
  | { type: "read"; x: number; y: number }
);

export type Response = { id: number } & (
  | { type: "scene"; manifest: Manifest; rangeMm: number; marginMm: number }
  | { type: "relief"; width: number; height: number; rgba: ArrayBuffer }
  | { type: "pixels"; width: number; height: number; rgba: ArrayBuffer }
  | { type: "reading"; x: number; y: number; reading: Reading }
  | { type: "refused"; message: string }
  | { type: "error"; message: string }
);
