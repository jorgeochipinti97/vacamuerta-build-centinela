"use client";

import { useEffect, useRef } from "react";
import * as THREE from "three";

export interface NodeLabelProjection {
  id: string;
  title: string;
  sub: string;
  tone: "white" | "amber" | "rose" | "emerald";
  x: number;
  y: number;
  visible: boolean;
}

interface NodeSpec {
  id: string;
  title: string;
  sub: string;
  tone: "white" | "amber" | "rose" | "emerald";
  pos: [number, number, number];
  color: number;
  radius: number;
  pulse?: boolean;
}

// Clean, spacious 3D N-a-N Graph positioned on the right side of the frame
const GRAPH_NODES: NodeSpec[] = [
  // Layer 1: OC Marco
  {
    id: "OC-9041",
    title: "OC-9041",
    sub: "OC Marco",
    tone: "white",
    pos: [-2.2, 0.4, 0],
    color: 0xffffff,
    radius: 0.24,
  },
  // Layer 2: Partes & Remitos
  {
    id: "PD-408",
    title: "PD-408",
    sub: "Standby · Sin firma",
    tone: "amber",
    pos: [0.3, 1.8, 0.9],
    color: 0xf59e0b,
    radius: 0.17,
    pulse: true,
  },
  {
    id: "REM-891",
    title: "REM-891",
    sub: "Duplicado (2x)",
    tone: "rose",
    pos: [0.3, 0.2, -0.7],
    color: 0xf43f5e,
    radius: 0.21,
    pulse: true,
  },
  {
    id: "REM-890",
    title: "REM-890",
    sub: "60 tn · OK",
    tone: "emerald",
    pos: [0.3, -1.4, 0.5],
    color: 0x10b981,
    radius: 0.17,
  },
  // Layer 3: Facturas
  {
    id: "FAC-18105",
    title: "FAC-18105",
    sub: "Pagada S1",
    tone: "emerald",
    pos: [3.0, 1.1, 0.4],
    color: 0x10b981,
    radius: 0.2,
  },
  {
    id: "FAC-18291",
    title: "FAC-18291",
    sub: "-$4.2k Desvío",
    tone: "rose",
    pos: [3.0, -0.9, -0.5],
    color: 0xf43f5e,
    radius: 0.23,
    pulse: true,
  },
];

const GRAPH_EDGES: { from: number; to: number; color: number; conflict?: boolean }[] = [
  { from: 0, to: 1, color: 0xf59e0b },
  { from: 0, to: 2, color: 0xf43f5e, conflict: true },
  { from: 0, to: 3, color: 0x10b981 },
  { from: 2, to: 4, color: 0xf43f5e, conflict: true },
  { from: 2, to: 5, color: 0xf43f5e, conflict: true },
  { from: 3, to: 5, color: 0x10b981 },
  { from: 3, to: 4, color: 0x10b981 },
];

// Camera frames the graph cleanly on the right side across 4 slides (Portada -> Problema -> Solución -> Cierre/Demo)
const CAMERA_PRESETS: { pos: [number, number, number]; look: [number, number, number] }[] = [
  { pos: [-3.6, 1.8, 11.2], look: [-2.0, 0.2, 0] },
  { pos: [-3.2, 1.4, 10.2], look: [-1.8, 0.1, 0] },
  { pos: [-2.1, 2.3, 9.2], look: [-1.2, 0.2, 0] },
  { pos: [-3.0, 2.0, 11.0], look: [-1.6, 0.2, 0] },
];

function createGlowTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = 64;
  const ctx = c.getContext("2d")!;
  const g = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
  g.addColorStop(0, "rgba(255,255,255,0.95)");
  g.addColorStop(0.25, "rgba(255,255,255,0.35)");
  g.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, 64, 64);
  return new THREE.CanvasTexture(c);
}

function buildMinimalRig(x: number, y: number, z: number): THREE.Group {
  const rig = new THREE.Group();
  rig.position.set(x, y, z);

  const pts: THREE.Vector3[] = [];
  const levels = 6;
  const height = 2.6;
  const baseW = 0.38;
  const topW = 0.12;

  for (let i = 0; i < levels; i++) {
    const t0 = i / levels;
    const t1 = (i + 1) / levels;
    const y0 = t0 * height;
    const y1 = t1 * height;
    const w0 = THREE.MathUtils.lerp(baseW, topW, t0);
    const w1 = THREE.MathUtils.lerp(baseW, topW, t1);

    const c0 = [
      new THREE.Vector3(-w0, y0, -w0),
      new THREE.Vector3(w0, y0, -w0),
      new THREE.Vector3(w0, y0, w0),
      new THREE.Vector3(-w0, y0, w0),
    ];
    const c1 = [
      new THREE.Vector3(-w1, y1, -w1),
      new THREE.Vector3(w1, y1, -w1),
      new THREE.Vector3(w1, y1, w1),
      new THREE.Vector3(-w1, y1, w1),
    ];
    for (let s = 0; s < 4; s++) {
      const n = (s + 1) % 4;
      pts.push(c0[s], c1[s]);
      pts.push(c1[s], c1[n]);
      pts.push(c0[s], c1[n]);
    }
  }

  rig.add(
    new THREE.LineSegments(
      new THREE.BufferGeometry().setFromPoints(pts),
      new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.35 })
    )
  );
  return rig;
}

export function ThreeDeckCanvas({
  slideIndex,
  freeExplore,
  onProjectLabels,
}: {
  slideIndex: number;
  freeExplore: boolean;
  onProjectLabels?: (labels: NodeLabelProjection[]) => void;
}) {
  const mountRef = useRef<HTMLDivElement | null>(null);
  const slideRef = useRef(slideIndex);
  const exploreRef = useRef(freeExplore);
  const labelCbRef = useRef(onProjectLabels);

  useEffect(() => {
    slideRef.current = slideIndex;
  }, [slideIndex]);

  useEffect(() => {
    exploreRef.current = freeExplore;
  }, [freeExplore]);

  useEffect(() => {
    labelCbRef.current = onProjectLabels;
  }, [onProjectLabels]);

  useEffect(() => {
    const container = mountRef.current;
    if (!container) return;

    const scene = new THREE.Scene();
    scene.fog = new THREE.FogExp2(0x000000, 0.04);

    const camera = new THREE.PerspectiveCamera(
      44,
      container.clientWidth / container.clientHeight,
      0.1,
      100
    );
    camera.position.set(-3.6, 1.8, 11.2);

    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    renderer.setSize(container.clientWidth, container.clientHeight);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    container.appendChild(renderer.domElement);

    scene.add(new THREE.AmbientLight(0xffffff, 0.5));
    const dir = new THREE.DirectionalLight(0xffffff, 1.1);
    dir.position.set(6, 10, 8);
    scene.add(dir);

    const grid = new THREE.GridHelper(36, 36, 0x1f1f1f, 0x0d0d0d);
    grid.position.set(0.5, -2.5, 0);
    scene.add(grid);

    const rig = buildMinimalRig(-2.2, -2.5, 0);
    scene.add(rig);

    const cluster = new THREE.Group();
    scene.add(cluster);

    const glowTex = createGlowTexture();
    const coreGeo = new THREE.IcosahedronGeometry(1, 1);
    const ringGeo = new THREE.RingGeometry(1.6, 1.74, 48);

    const nodeObjs: { spec: NodeSpec; core: THREE.Mesh; ring: THREE.Mesh }[] = [];

    for (const spec of GRAPH_NODES) {
      const core = new THREE.Mesh(
        coreGeo,
        new THREE.MeshStandardMaterial({
          color: spec.color,
          emissive: spec.color,
          emissiveIntensity: 0.85,
          roughness: 0.2,
          metalness: 0.4,
        })
      );
      core.position.set(...spec.pos);
      core.scale.setScalar(spec.radius);
      cluster.add(core);

      const ring = new THREE.Mesh(
        ringGeo,
        new THREE.MeshBasicMaterial({
          color: spec.color,
          side: THREE.DoubleSide,
          transparent: true,
          opacity: 0.45,
        })
      );
      ring.position.copy(core.position);
      ring.scale.setScalar(spec.radius);
      cluster.add(ring);

      const sprite = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: glowTex,
          color: spec.color,
          transparent: true,
          opacity: 0.42,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        })
      );
      sprite.position.copy(core.position);
      sprite.scale.setScalar(spec.radius * 7.5);
      cluster.add(sprite);

      nodeObjs.push({ spec, core, ring });
    }

    const pulseGeo = new THREE.SphereGeometry(0.045, 8, 8);
    const flows: {
      curve: THREE.QuadraticBezierCurve3;
      pulse: THREE.Mesh;
      speed: number;
      offset: number;
    }[] = [];

    for (let i = 0; i < GRAPH_EDGES.length; i++) {
      const e = GRAPH_EDGES[i];
      const p0 = new THREE.Vector3(...GRAPH_NODES[e.from].pos);
      const p2 = new THREE.Vector3(...GRAPH_NODES[e.to].pos);
      const mid = new THREE.Vector3().addVectors(p0, p2).multiplyScalar(0.5);
      mid.y += e.conflict ? 0.55 : 0.3;

      const curve = new THREE.QuadraticBezierCurve3(p0, mid, p2);
      const line = new THREE.Line(
        new THREE.BufferGeometry().setFromPoints(curve.getPoints(32)),
        new THREE.LineBasicMaterial({
          color: e.color,
          transparent: true,
          opacity: e.conflict ? 0.85 : 0.35,
        })
      );
      cluster.add(line);

      const pulse = new THREE.Mesh(
        pulseGeo,
        new THREE.MeshBasicMaterial({ color: 0xffffff })
      );
      cluster.add(pulse);
      flows.push({
        curve,
        pulse,
        speed: e.conflict ? 0.5 : 0.28,
        offset: i * 0.16,
      });
    }

    let dragging = false;
    let prev = { x: 0, y: 0 };
    const orbit = { yaw: -0.25, pitch: 0.15, zoom: 0 };
    const hover = { x: 0, y: 0 };

    const onDown = (e: PointerEvent) => {
      dragging = true;
      prev = { x: e.clientX, y: e.clientY };
    };
    const onUp = () => {
      dragging = false;
    };
    const onMove = (e: PointerEvent) => {
      hover.x = (e.clientX / window.innerWidth) * 2 - 1;
      hover.y = (e.clientY / window.innerHeight) * 2 - 1;
      if (dragging) {
        orbit.yaw -= (e.clientX - prev.x) * 0.007;
        orbit.pitch = Math.max(-0.4, Math.min(0.65, orbit.pitch + (e.clientY - prev.y) * 0.005));
        prev = { x: e.clientX, y: e.clientY };
      }
    };
    const onWheel = (e: WheelEvent) => {
      if (!exploreRef.current) return;
      orbit.zoom = Math.max(-4, Math.min(7, orbit.zoom + e.deltaY * 0.008));
    };

    window.addEventListener("pointerdown", onDown);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("wheel", onWheel, { passive: true });

    const onResize = () => {
      if (!container) return;
      camera.aspect = container.clientWidth / container.clientHeight;
      camera.updateProjectionMatrix();
      renderer.setSize(container.clientWidth, container.clientHeight);
    };
    window.addEventListener("resize", onResize);

    const targetPos = new THREE.Vector3();
    const currentLook = new THREE.Vector3(-2.0, 0.2, 0);
    const targetLook = new THREE.Vector3();
    const worldPos = new THREE.Vector3();
    const clock = new THREE.Clock();
    let raf = 0;
    let frame = 0;

    const tick = () => {
      raf = requestAnimationFrame(tick);
      const t = clock.getElapsedTime();
      const preset = CAMERA_PRESETS[slideRef.current] ?? CAMERA_PRESETS[0];

      if (exploreRef.current) {
        const r = 8.8 + orbit.zoom;
        targetPos.set(
          Math.sin(orbit.yaw) * r,
          1.4 + orbit.pitch * 5,
          Math.cos(orbit.yaw) * r
        );
        targetLook.set(0.3, 0.1, 0);
      } else {
        targetPos.set(
          preset.pos[0] + hover.x * 0.45,
          preset.pos[1] - hover.y * 0.3,
          preset.pos[2]
        );
        targetLook.set(...preset.look);
      }

      camera.position.lerp(targetPos, 0.055);
      currentLook.lerp(targetLook, 0.06);
      camera.lookAt(currentLook);

      cluster.rotation.y = Math.sin(t * 0.25) * 0.08;

      for (const n of nodeObjs) {
        n.core.rotation.y = t * 0.7;
        n.ring.lookAt(camera.position);
        if (n.spec.pulse) {
          n.ring.scale.setScalar(n.spec.radius * (1 + Math.sin(t * 3.2) * 0.18));
        }
      }

      for (const f of flows) {
        const u = (t * f.speed + f.offset) % 1;
        f.curve.getPoint(u, f.pulse.position);
      }

      renderer.render(scene, camera);

      frame++;
      if (labelCbRef.current && frame % 2 === 0 && container) {
        const w = container.clientWidth;
        const h = container.clientHeight;
        const projected: NodeLabelProjection[] = nodeObjs.map((n) => {
          n.core.getWorldPosition(worldPos);
          worldPos.project(camera);
          const x = (worldPos.x * 0.5 + 0.5) * w;
          const y = (-worldPos.y * 0.5 + 0.5) * h;
          const inFront = worldPos.z > -1 && worldPos.z < 1;
          const clearOfLeftText = exploreRef.current || x > w * 0.41;
          return {
            id: n.spec.id,
            title: n.spec.title,
            sub: n.spec.sub,
            tone: n.spec.tone,
            x,
            y,
            visible: inFront && clearOfLeftText,
          };
        });
        labelCbRef.current(projected);
      }
    };

    tick();

    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("wheel", onWheel);
      window.removeEventListener("resize", onResize);
      renderer.dispose();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return (
    <div
      ref={mountRef}
      className={`fixed inset-0 z-0 ${
        freeExplore ? "cursor-grab active:cursor-grabbing" : "pointer-events-none"
      }`}
    />
  );
}
