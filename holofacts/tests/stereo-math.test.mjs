import assert from "node:assert/strict";
import test from "node:test";

import {
  HeadPoseFilter,
  PX_PER_DEG_XREAL_1S,
  pxPerDeg,
  setScreenScale,
} from "../runtime/holofact-core.js";
import {
  computeOffAxisFrustums,
  evaluateStereoAudit,
  projectCamLocalPoint,
} from "../runtime/holofact-stereo.js";

test("off-axis frustums have zero disparity at convergence plane and zero vertical disparity", () => {
  const D = 3.2;
  const { left, right } = computeOffAxisFrustums({
    fovDeg: 40,
    aspect: 16 / 9,
    near: 0.05,
    far: 100,
    ipd: 0.12,
    convergenceDist: D,
  });

  // Vertical bounds must be identical (zero toe-in vertical disparity)
  assert.equal(left.top, right.top);
  assert.equal(left.bottom, right.bottom);

  // Center point on convergence plane: exact 0 disparity
  const cL = projectCamLocalPoint([0, 0, -D], left);
  const cR = projectCamLocalPoint([0, 0, -D], right);
  assert.ok(Math.abs(cL.ndcX) < 1e-9);
  assert.ok(Math.abs(cR.ndcX) < 1e-9);
  assert.ok(Math.abs(cL.ndcX - cR.ndcX) < 1e-9);

  // Off-center corner on convergence plane: zero horizontal AND zero vertical disparity
  const kL = projectCamLocalPoint([1.2, 0.7, -D], left);
  const kR = projectCamLocalPoint([1.2, 0.7, -D], right);
  assert.ok(Math.abs(kL.ndcX - kR.ndcX) < 1e-9);
  assert.ok(Math.abs(kL.ndcY - kR.ndcY) < 1e-9);
});

test("crossed pop-out shifts Left right (+) and Right left (-); recessed shifts opposite", () => {
  const D = 3.0;
  const { left, right } = computeOffAxisFrustums({
    fovDeg: 40,
    aspect: 16 / 9,
    near: 0.05,
    far: 100,
    ipd: 0.11,
    convergenceDist: D,
  });

  // In front of screen (pop-out: z = -2.2 > -3.0)
  const nearL = projectCamLocalPoint([0, 0, -2.2], left);
  const nearR = projectCamLocalPoint([0, 0, -2.2], right);
  assert.ok(nearL.ndcX > 0, "Left eye should shift right for pop-out");
  assert.ok(nearR.ndcX < 0, "Right eye should shift left for pop-out");
  assert.ok(nearL.ndcX - nearR.ndcX > 0, "Crossed disparity must be positive");
  assert.ok(Math.abs(nearL.ndcY - nearR.ndcY) < 1e-9);

  // Behind screen (recessed: z = -4.5 < -3.0)
  const farL = projectCamLocalPoint([0, 0, -4.5], left);
  const farR = projectCamLocalPoint([0, 0, -4.5], right);
  assert.ok(farL.ndcX < 0, "Left eye should shift left for recessed");
  assert.ok(farR.ndcX > 0, "Right eye should shift right for recessed");
  assert.ok(farL.ndcX - farR.ndcX < 0, "Uncrossed disparity must be negative");
});

test("evaluateStereoAudit passes comfortable centered scene and flags violations", () => {
  const clean = evaluateStereoAudit([
    {
      name: "center-orb",
      isCard: false,
      points: [{ ndcLx: 0.015, ndcLy: 0.0, ndcRx: -0.015, ndcRy: 0.0 }], // +28.8px crossed, centered
    },
    {
      name: "card-main",
      isCard: true,
      points: [{ ndcLx: 0.002, ndcLy: 0.2, ndcRx: -0.002, ndcRy: 0.2 }], // +3.8px
    },
  ]);
  assert.equal(clean.ok, true);
  assert.equal(clean.windowEdgeViolations.length, 0);
  assert.equal(clean.textCardIssues.length, 0);
  assert.equal(clean.divergenceViolation, false);

  // Window-edge violation: pop-out (+19.2px) touching left bezel (ndc = -0.94 -> u = 0.03 < 0.08)
  const edgeBad = evaluateStereoAudit([
    {
      name: "edge-popout",
      isCard: false,
      points: [{ ndcLx: -0.93, ndcLy: 0.0, ndcRx: -0.95, ndcRy: 0.0 }],
    },
  ]);
  assert.equal(edgeBad.ok, false);
  assert.equal(edgeBad.windowEdgeViolations.length, 1);
  assert.equal(edgeBad.windowEdgeViolations[0].edge, "left");

  // Wall-eyed divergence (-76.8px < -64px)
  const divBad = evaluateStereoAudit([
    {
      name: "too-far-bg",
      isCard: false,
      points: [{ ndcLx: -0.04, ndcLy: 0.0, ndcRx: 0.04, ndcRy: 0.0 }],
    },
  ]);
  assert.equal(divBad.ok, false);
  assert.equal(divBad.divergenceViolation, true);

  // Wide mesh whose front vertex pops out at screen center (u=0.50) while far recessed edge sits at u=0.03:
  // must NOT raise a false-positive window-edge violation because no protruding point touches the bezel.
  const noFalseEdge = evaluateStereoAudit([
    {
      name: "wide-receding-plane",
      isCard: false,
      points: [
        { ndcLx: 0.01, ndcLy: 0.0, ndcRx: -0.01, ndcRy: 0.0 },    // front center (+19.2px pop-out, u=0.5)
        { ndcLx: -0.95, ndcLy: 0.0, ndcRx: -0.93, ndcRy: 0.0 },   // far left edge (-19.2px recessed, u=0.03)
      ],
    },
  ]);
  assert.equal(noFalseEdge.ok, true);
  assert.equal(noFalseEdge.windowEdgeViolations.length, 0);
});

test("off-axis projection disparity matches closed-form analytical optical equation to 1e-6", () => {
  const fovDeg = 40;
  const aspect = 16 / 9;
  const D = 3.5;
  const ipd = 0.125;
  const eyeW = 1920;
  const { left, right } = computeOffAxisFrustums({ fovDeg, aspect, near: 0.05, far: 100, ipd, convergenceDist: D });

  const screenWidthAtD = 2 * D * Math.tan((fovDeg * Math.PI) / 360) * aspect;
  for (const depth of [2.4, 3.0, 3.5, 4.4, 6.2]) {
    const pL = projectCamLocalPoint([0.35, -0.2, -depth], left);
    const pR = projectCamLocalPoint([0.35, -0.2, -depth], right);
    const measuredPx = (pL.ndcX - pR.ndcX) * 0.5 * eyeW;
    const expectedPx = eyeW * (ipd / screenWidthAtD) * ((D - depth) / depth);
    assert.ok(
      Math.abs(measuredPx - expectedPx) < 1e-6,
      `depth=${depth}: measured=${measuredPx} expected=${expectedPx}`
    );
    assert.ok(Math.abs(pL.ndcY - pR.ndcY) < 1e-9, "vertical disparity must stay identically zero");
  }
});

test("HeadPoseFilter spring mode tracks turns and decays cleanly on rest/recenter", () => {
  const f = new HeadPoseFilter({ mode: "spring" });
  let t = 1000;
  // Simulate turning head left (+gy) for 0.3s
  for (let i = 0; i < 18; i++) {
    t += 16;
    f.ingest({ connected: true, worn: true, gyro: [0, 0.8, 0], rel: [10, 0, 0] }, t);
  }
  const turned = f.snapshot();
  assert.ok(turned.x > 0.25, `Expected positive spring x, got ${turned.x}`);

  // Recenter zeroes spring immediately
  f.recenter();
  for (let i = 0; i < 40; i++) {
    t += 16;
    f.ingest({ connected: true, worn: true, gyro: [0, 0, 0], rel: [0, 0, 0] }, t);
  }
  assert.ok(Math.abs(f.snapshot().x) < 0.02);
});

test("angular disparity follows the glasses' screen size", () => {
  assert.equal(pxPerDeg(), PX_PER_DEG_XREAL_1S);
  setScreenScale(1.3);
  assert.ok(Math.abs(pxPerDeg() - PX_PER_DEG_XREAL_1S / 1.3) < 1e-9);
  for (const bad of [0, -1, NaN, "x", undefined, 1000]) setScreenScale(bad);
  assert.ok(Math.abs(pxPerDeg() - PX_PER_DEG_XREAL_1S / 1.3) < 1e-9, "bad values are ignored");
  setScreenScale(1);
  assert.equal(pxPerDeg(), PX_PER_DEG_XREAL_1S);
});
