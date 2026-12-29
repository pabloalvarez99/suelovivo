export const LAYERS = ["phase", "los", "sigma", "coherence", "height"] as const;
export type LayerName = (typeof LAYERS)[number];
export type Lang = "es" | "en";
export type Mode = "rings" | "mm";

export interface Manifest {
  version: 1;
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
}

export type Request =
  | { type: "load"; url: string; mode: Mode }
  | { type: "mode"; mode: Mode }
  | { type: "read"; x: number; y: number };

export type Response =
  | { type: "scene"; manifest: Manifest; rangeMm: number; marginMm: number }
  | { type: "relief"; width: number; height: number; rgba: ArrayBuffer }
  | { type: "pixels"; width: number; height: number; rgba: ArrayBuffer }
  | { type: "reading"; x: number; y: number; reading: Reading }
  | { type: "refused"; message: string }
  | { type: "error"; message: string };
