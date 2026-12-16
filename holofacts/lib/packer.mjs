// Self-contained single-file packer for Holofacts (`holofact-view --pack`).
// Inlines `holofact-core.js` + `holofact-stereo.js` or `holofact-layers.js` so the
// output works both inline inside T3 Code `html_render` (sandboxed, <=512 KB) AND
// 100% offline inside `holofact-view` (local `/runtime/three.min.js`).

import fs from "node:fs";
import path from "node:path";

function stripModuleSyntaxForConcat(src) {
  let out = src;
  // Remove relative imports from ./holofact-core.js (multiline or single-line)
  out = out.replace(/^\s*import\s+[\s\S]*?from\s+["']\.\/holofact-core\.js["'];?\s*$/gm, "");
  // Convert `export const|let|var|function|async function|class` -> local declaration
  out = out.replace(/^\s*export\s+(?=(const|let|var|function|async\s+function|class)\b)/gm, "");
  return out;
}

export function buildInlinedRuntimeBundle({ runtimeDir, includeStereo, includeLayers }) {
  const parts = [];
  const coreSrc = fs.readFileSync(path.join(runtimeDir, "holofact-core.js"), "utf8");
  parts.push("// --- bundled holofact-core.js ---\n" + stripModuleSyntaxForConcat(coreSrc));

  if (includeStereo) {
    const stereoSrc = fs.readFileSync(path.join(runtimeDir, "holofact-stereo.js"), "utf8");
    parts.push("// --- bundled holofact-stereo.js ---\n" + stripModuleSyntaxForConcat(stereoSrc));
  }
  if (includeLayers) {
    const layersSrc = fs.readFileSync(path.join(runtimeDir, "holofact-layers.js"), "utf8");
    parts.push("// --- bundled holofact-layers.js ---\n" + stripModuleSyntaxForConcat(layersSrc));
  }

  return parts.join("\n\n");
}

export function packHolofactHtml(htmlPath, { runtimeDir, threePath = null, inlineThree = true } = {}) {
  let html = fs.readFileSync(htmlPath, "utf8");

  const usesStereo =
    /from\s+["']\/runtime\/holofact-stereo\.js["']/.test(html) ||
    /src=["']\/runtime\/holofact-stereo\.js["']/.test(html);
  const usesLayers =
    /src=["']\/runtime\/holofact-layers\.js["']/.test(html) ||
    /from\s+["']\/runtime\/holofact-layers\.js["']/.test(html);

  if (!usesStereo && !usesLayers) {
    return html;
  }

  // Inline or remove `/runtime/three.min.js` so sandboxed html_preview/html_render runs 100% offline with 0 404s
  const threeTagRe = /<script\s+[^>]*src=["']\/runtime\/three\.min\.js["'][^>]*><\/script>\s*/gi;
  const resolvedThree =
    threePath ||
    [
      path.join(runtimeDir, "three.min.js"),
      "/usr/share/omarchy/default/games/vibes/three.min.js",
    ].find((p) => fs.existsSync(p));

  if (usesStereo && inlineThree && resolvedThree && fs.existsSync(resolvedThree)) {
    const threeSrc = fs.readFileSync(resolvedThree, "utf8").replace(/<\/script>/gi, "<\\/script>");
    if (threeTagRe.test(html)) {
      html = html.replace(threeTagRe, () => `<script>${threeSrc}</script>\n`);
    } else if (/<\/head>/i.test(html)) {
      html = html.replace(/<\/head>/i, () => `<script>${threeSrc}</script>\n</head>`);
    } else {
      html = `<script>${threeSrc}</script>\n` + html;
    }
  } else {
    html = html.replace(threeTagRe, "");
  }

  const runtimeBundle = buildInlinedRuntimeBundle({
    runtimeDir,
    includeStereo: usesStereo,
    includeLayers: usesLayers,
  }).replace(/<\/script>/gi, "<\\/script>");

  if (usesStereo) {
    // Inline runtime right inside the author's `<script type="module">` importing holofact-stereo.js
    const importRe = /import\s*\{[^}]*\}\s*from\s*["']\/runtime\/holofact-stereo\.js["'];?/g;
    if (importRe.test(html)) {
      let injected = false;
      html = html.replace(importRe, () => {
        if (injected) return "";
        injected = true;
        return runtimeBundle;
      });
    } else {
      const stereoTagRe = /<script\s+[^>]*src=["']\/runtime\/holofact-stereo\.js["'][^>]*><\/script>/gi;
      html = html.replace(stereoTagRe, () => `<script type="module">\n${runtimeBundle}\n</script>`);
    }
  } else if (usesLayers) {
    const layersTagRe = /<script\s+[^>]*src=["']\/runtime\/holofact-layers\.js["'][^>]*><\/script>/gi;
    if (layersTagRe.test(html)) {
      html = html.replace(layersTagRe, () => `<script type="module">\n${runtimeBundle}\n</script>`);
    } else {
      const importRe = /import\s*\{[^}]*\}\s*from\s*["']\/runtime\/holofact-layers\.js["'];?/g;
      html = html.replace(importRe, () => runtimeBundle);
    }
  }

  return html;
}
