import assert from "node:assert/strict";
import test from "node:test";

import {
  clampDepth,
  computeLayerShiftPx,
  evaluateLayersAudit,
  rewriteSvgIdsInString,
} from "../runtime/holofact-layers.js";

test("clampDepth constrains depths to comfortable hardware bounds", () => {
  assert.equal(clampDepth(0), 0);
  assert.equal(clampDepth(-5), -1.2);
  assert.equal(clampDepth(10), 3.5);
  assert.equal(clampDepth("not-a-number"), 0);
});

test("computeLayerShiftPx follows XREAL 1S crossed/uncrossed sign convention", () => {
  // Pop-out: depth = -0.5, base = 20 -> +10px total crossed (Left +5, Right -5)
  const popL = computeLayerShiftPx({ depth: -0.5, baseDisparityPx: 20, depthGain: 1, eyeSign: +1 });
  const popR = computeLayerShiftPx({ depth: -0.5, baseDisparityPx: 20, depthGain: 1, eyeSign: -1 });
  assert.equal(popL.dx, +5);
  assert.equal(popR.dx, -5);
  assert.equal(popL.totalDisparityPx, +10);

  // Recessed: depth = +1.5, base = 20 -> -30px total uncrossed (Left -15, Right +15)
  const recL = computeLayerShiftPx({ depth: 1.5, baseDisparityPx: 20, depthGain: 1, eyeSign: +1 });
  const recR = computeLayerShiftPx({ depth: 1.5, baseDisparityPx: 20, depthGain: 1, eyeSign: -1 });
  assert.equal(recL.dx, -15);
  assert.equal(recR.dx, +15);
  assert.equal(recL.totalDisparityPx, -30);

  // Zero-parallax focal plane stays pinned at exact 0 regardless of head parallax
  const zero = computeLayerShiftPx({
    depth: 0,
    baseDisparityPx: 20,
    depthGain: 1.5,
    eyeSign: +1,
    headX: 0.9,
    headY: -0.5,
  });
  assert.equal(zero.dx, 0);
  assert.equal(zero.dy, 0);

  // Physical head-parallax signs (eyeSign neutral via depthGain=0):
  // Head turns LEFT (headX > 0) -> foreground (depth < 0) shifts RIGHT (+), background (depth > 0) shifts LEFT (-)
  // Head pitches UP (headY > 0) -> foreground shifts DOWN (+y CSS), background shifts UP (-y CSS)
  const fgHead = computeLayerShiftPx({ depth: -0.5, depthGain: 0, headX: +1, headY: +1, parallaxPx: 20 });
  const bgHead = computeLayerShiftPx({ depth: +1.5, depthGain: 0, headX: +1, headY: +1, parallaxPx: 20 });
  assert.ok(fgHead.dx > 0 && fgHead.dy > 0);
  assert.ok(bgHead.dx < 0 && bgHead.dy < 0);
});

test("rewriteSvgIdsInString prevents duplicate SVG defs/gradient/marker collisions across eyes", () => {
  const svg = `
    <svg>
      <defs>
        <linearGradient id="flowCyan"><stop offset="0%"/></linearGradient>
        <marker id="arrowHead"><polygon points="0 0,8 3.5,0 7"/></marker>
      </defs>
      <path stroke="url(#flowCyan)" marker-end="url(#arrowHead)" href="#flowCyan" />
      <label for="flowCyan">Keep label text flowCyan untouched</label>
    </svg>
  `;
  const rewritten = rewriteSvgIdsInString(svg, "-hf-r");
  assert.ok(rewritten.includes('id="flowCyan-hf-r"'));
  assert.ok(rewritten.includes('id="arrowHead-hf-r"'));
  assert.ok(rewritten.includes('url(#flowCyan-hf-r)'));
  assert.ok(rewritten.includes('url(#arrowHead-hf-r)'));
  assert.ok(rewritten.includes('href="#flowCyan-hf-r"'));
  assert.ok(rewritten.includes('for="flowCyan-hf-r"'));
  assert.ok(rewritten.includes("Keep label text flowCyan untouched"));
});

test("evaluateLayersAudit validates clean 2.5D stacks and catches bezel clips", () => {
  const clean = evaluateLayersAudit(
    [
      { name: "bg", depth: 1.5, left: 0, right: 1920, top: 0, bottom: 1080, isText: false },
      { name: "main", depth: 0.0, left: 180, right: 1740, top: 180, bottom: 700, isText: true },
      { name: "badge", depth: -0.5, left: 400, right: 1520, top: 760, bottom: 860, isText: false },
    ],
    { baseDisparityPx: 16 }
  );
  assert.equal(clean.ok, true);
  assert.equal(clean.maxCrossedPx, 8);
  assert.equal(clean.maxUncrossedPx, -24);

  // Pop-out touching right edge (> 1920 * 0.92 = 1766.4)
  const edgeClip = evaluateLayersAudit(
    [{ name: "edge-pop", depth: -0.6, left: 1500, right: 1890, top: 200, bottom: 320, isText: false }],
    { baseDisparityPx: 16 }
  );
  assert.equal(edgeClip.ok, false);
  assert.equal(edgeClip.windowEdgeViolations.length, 1);
  assert.equal(edgeClip.windowEdgeViolations[0].edge, "right");
});
