// Minimal dual-mode bootstrapper for single-file Holofacts.
// Automatically resolves local offline `/runtime/*` under `holofact-view`
// or falls back to already-inlined globals when packed for T3 Code `html_render`.

export async function loadHolofactStereo() {
  if (typeof window !== "undefined" && window.Holofact && window.THREE) {
    return { Holofact: window.Holofact, THREE: window.THREE };
  }
  const mod = await import("/runtime/holofact-stereo.js");
  return { Holofact: mod.Holofact, THREE: mod.THREE };
}

export async function loadHolofactLayers() {
  if (typeof window !== "undefined" && window.Holofact) {
    return { HolofactLayers: window.Holofact };
  }
  const mod = await import("/runtime/holofact-layers.js");
  return { HolofactLayers: mod.HolofactLayers };
}
