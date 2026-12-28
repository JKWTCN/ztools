export function basename(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

export function lutName(path: string) {
  return basename(path).replace(/\.cube$/i, "").replace(/[^a-z0-9 _-]+/gi, "_").slice(0, 19).trim() || "Photo_LUT";
}
