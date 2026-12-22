import * as THREE from "three";

// ---------- shared textures ----------

let screenTexture: THREE.CanvasTexture | null = null;

export function getScreenTexture(): THREE.CanvasTexture {
  if (screenTexture) return screenTexture;
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 160;
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#0b0d16";
  ctx.fillRect(0, 0, 256, 160);
  // fake UI: header bar + code-ish lines
  ctx.fillStyle = "#1c2030";
  ctx.fillRect(0, 0, 256, 22);
  const colors = ["#7dd3fc", "#f9a8d4", "#a5b4fc", "#86efac", "#fcd34d", "#fca5a5"];
  let y = 32;
  let seed = 7;
  while (y < 150) {
    const indent = (seed % 3) * 14;
    const w = 40 + ((seed * 37) % 140);
    ctx.fillStyle = colors[seed % colors.length];
    ctx.globalAlpha = 0.85;
    ctx.fillRect(12 + indent, y, w, 5);
    seed = (seed * 1103515245 + 12345) % 2147483647;
    y += 11;
  }
  ctx.globalAlpha = 1;
  screenTexture = new THREE.CanvasTexture(c);
  screenTexture.colorSpace = THREE.SRGBColorSpace;
  return screenTexture;
}

let labelTextures: Record<string, THREE.CanvasTexture> = {};

export function getLabelTexture(name: string, color: string): THREE.CanvasTexture {
  if (labelTextures[name]) return labelTextures[name];
  const c = document.createElement("canvas");
  c.width = 512;
  c.height = 128;
  const ctx = c.getContext("2d")!;
  ctx.clearRect(0, 0, 512, 128);
  // pixel plate: white face, hard ink outline, department colour block, text shrunk to fit
  ctx.fillStyle = "#151922";
  ctx.fillRect(20, 30, 480, 76); // hard offset shadow
  ctx.fillStyle = "#151922";
  ctx.fillRect(12, 22, 480, 76); // outline
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(16, 26, 472, 68);
  ctx.fillStyle = color;
  ctx.fillRect(16, 26, 34, 68);
  ctx.fillStyle = "#151922";
  ctx.textBaseline = "middle";
  let size = 36;
  do {
    ctx.font = `700 ${size}px -apple-system, 'Helvetica Neue', sans-serif`;
    size -= 2;
  } while (ctx.measureText(name).width > 410 && size > 16);
  ctx.fillText(name, 64, 62);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  labelTextures[name] = tex;
  return tex;
}

// ---------- materials ----------

export function matte(color: string, opts: Partial<THREE.MeshStandardMaterialParameters> = {}) {
  return new THREE.MeshStandardMaterial({ color, roughness: 0.9, metalness: 0.05, ...opts });
}

// ---------- furniture ----------

export function makeDesk(color: string): THREE.Group {
  const g = new THREE.Group();
  const top = new THREE.Mesh(new THREE.BoxGeometry(1.9, 0.09, 0.95), matte("#3d382e"));
  top.position.y = 0.78;
  top.castShadow = true;
  top.receiveShadow = true;
  g.add(top);
  // panel legs
  const legGeo = new THREE.BoxGeometry(0.07, 0.78, 0.85);
  const legMat = matte("#2c2820");
  const l1 = new THREE.Mesh(legGeo, legMat);
  l1.position.set(-0.85, 0.39, 0);
  const l2 = new THREE.Mesh(legGeo, legMat);
  l2.position.set(0.85, 0.39, 0);
  l1.castShadow = l2.castShadow = true;
  g.add(l1, l2);
  // accent strip on desk front
  const strip = new THREE.Mesh(
    new THREE.BoxGeometry(1.9, 0.03, 0.02),
    new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 0.7 })
  );
  strip.position.set(0, 0.72, 0.48);
  g.add(strip);
  return g;
}

export function makeMonitor(color: string): THREE.Group {
  const g = new THREE.Group();
  const stand = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.06, 0.22, 8), matte("#26231b"));
  stand.position.y = 0.11;
  const foot = new THREE.Mesh(new THREE.CylinderGeometry(0.14, 0.16, 0.03, 12), matte("#26231b"));
  foot.position.y = 0.015;
  const frame = new THREE.Mesh(new THREE.BoxGeometry(0.95, 0.6, 0.05), matte("#1d1a14"));
  frame.position.y = 0.55;
  frame.castShadow = true;
  const screenMat = new THREE.MeshStandardMaterial({
    color: "#000000",
    emissive: new THREE.Color(color),
    emissiveIntensity: 0.55,
    emissiveMap: getScreenTexture(),
    map: getScreenTexture(),
    roughness: 0.4,
  });
  const screen = new THREE.Mesh(new THREE.PlaneGeometry(0.86, 0.5), screenMat);
  screen.position.set(0, 0.55, 0.028);
  g.add(stand, foot, frame, screen);
  g.userData.screenMat = screenMat;
  return g;
}

export function makeChair(color: string): THREE.Group {
  const g = new THREE.Group();
  const seat = new THREE.Mesh(new THREE.BoxGeometry(0.5, 0.08, 0.5), matte(color));
  seat.position.y = 0.45;
  seat.castShadow = true;
  const back = new THREE.Mesh(new THREE.BoxGeometry(0.5, 0.55, 0.07), matte(color));
  back.position.set(0, 0.75, -0.22);
  back.castShadow = true;
  const post = new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.04, 0.42, 8), matte("#26231b"));
  post.position.y = 0.22;
  const base = new THREE.Mesh(new THREE.CylinderGeometry(0.22, 0.25, 0.04, 12), matte("#26231b"));
  base.position.y = 0.02;
  g.add(seat, back, post, base);
  return g;
}

export function makePlant(): THREE.Group {
  const g = new THREE.Group();
  const pot = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.12, 0.26, 10), matte("#4a3f3a"));
  pot.position.y = 0.13;
  pot.castShadow = true;
  const leafMat = matte("#3f7d4e", { roughness: 1 });
  const f1 = new THREE.Mesh(new THREE.IcosahedronGeometry(0.24, 0), leafMat);
  f1.position.y = 0.48;
  f1.castShadow = true;
  const f2 = new THREE.Mesh(new THREE.IcosahedronGeometry(0.17, 0), leafMat);
  f2.position.set(0.1, 0.62, 0.05);
  f2.castShadow = true;
  g.add(pot, f1, f2);
  return g;
}

// ---------- agent character ----------

export interface AgentRig {
  group: THREE.Group;
  body: THREE.Mesh;
  head: THREE.Mesh;
  armL: THREE.Mesh;
  armR: THREE.Mesh;
  halo: THREE.Mesh;
  phase: number;
  working: boolean;
  /** Visual state: idle, sleeping, waking, inspecting, working, thinking, waiting, reviewing, asking, ready, failed. */
  mode: string;
  homeColor: string | number;
}

export function makeAgent(color: string): AgentRig {
  const g = new THREE.Group();
  const bodyMat = matte(color, { roughness: 0.7 });
  const body = new THREE.Mesh(new THREE.CapsuleGeometry(0.2, 0.3, 6, 12), bodyMat);
  body.position.y = 0.5;
  body.castShadow = true;
  const head = new THREE.Mesh(new THREE.SphereGeometry(0.17, 16, 12), matte("#f0e6d8", { roughness: 0.6 }));
  head.position.y = 0.92;
  head.castShadow = true;
  // visor / eyes band
  const visor = new THREE.Mesh(
    new THREE.BoxGeometry(0.26, 0.06, 0.18),
    new THREE.MeshStandardMaterial({ color: "#111", emissive: color, emissiveIntensity: 0.9 })
  );
  visor.position.set(0, 0.94, 0.06);
  const armGeo = new THREE.CapsuleGeometry(0.05, 0.22, 4, 8);
  const armL = new THREE.Mesh(armGeo, bodyMat);
  armL.position.set(-0.26, 0.55, 0.08);
  armL.rotation.x = -0.7;
  const armR = new THREE.Mesh(armGeo, bodyMat);
  armR.position.set(0.26, 0.55, 0.08);
  armR.rotation.x = -0.7;
  // halo indicator (shown when working)
  const halo = new THREE.Mesh(
    new THREE.TorusGeometry(0.16, 0.025, 8, 24),
    new THREE.MeshStandardMaterial({
      color,
      emissive: color,
      emissiveIntensity: 1.4,
      transparent: true,
      opacity: 0.9,
    })
  );
  halo.rotation.x = Math.PI / 2;
  halo.position.y = 1.28;
  halo.visible = false;
  g.add(body, head, visor, armL, armR, halo);
  return { group: g, body, head, armL, armR, halo, phase: Math.random() * Math.PI * 2, working: false, mode: "idle", homeColor: color };
}

// ---------- department props ----------

export function makeDeptProps(deptId: string, color: string): THREE.Group {
  const g = new THREE.Group();
  switch (deptId) {
    case "game": {
      // arcade cabinet
      const cab = new THREE.Group();
      const body = new THREE.Mesh(new THREE.BoxGeometry(0.7, 1.7, 0.6), matte("#2a251b"));
      body.position.y = 0.85;
      body.castShadow = true;
      const screen = new THREE.Mesh(
        new THREE.PlaneGeometry(0.5, 0.4),
        new THREE.MeshStandardMaterial({ color: "#000", emissive: color, emissiveIntensity: 1.1 })
      );
      screen.position.set(0, 1.25, 0.31);
      const panel = new THREE.Mesh(new THREE.BoxGeometry(0.7, 0.1, 0.3), matte("#3b3426"));
      panel.position.set(0, 0.95, 0.35);
      panel.rotation.x = -0.4;
      cab.add(body, screen, panel);
      cab.position.set(-3.1, 0, 2.6);
      cab.rotation.y = 0.5;
      g.add(cab);
      // floating pixel cubes
      for (let i = 0; i < 5; i++) {
        const cube = new THREE.Mesh(
          new THREE.BoxGeometry(0.14, 0.14, 0.14),
          new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 0.8 })
        );
        cube.position.set(-2 + i * 0.9, 2.2 + Math.sin(i * 2.1) * 0.4, 2.2 + Math.cos(i * 1.7) * 0.8);
        cube.userData.float = { base: cube.position.y, speed: 0.8 + i * 0.15, offset: i * 1.3 };
        cube.name = "floatCube";
        g.add(cube);
      }
      break;
    }
    case "video": {
      // camera on tripod
      const trip = new THREE.Group();
      const legGeo = new THREE.CylinderGeometry(0.025, 0.025, 1.3, 6);
      for (let i = 0; i < 3; i++) {
        const leg = new THREE.Mesh(legGeo, matte("#26231b"));
        const a = (i / 3) * Math.PI * 2;
        leg.position.set(Math.cos(a) * 0.25, 0.62, Math.sin(a) * 0.25);
        leg.rotation.z = Math.cos(a) * 0.22;
        leg.rotation.x = -Math.sin(a) * 0.22;
        trip.add(leg);
      }
      const cam = new THREE.Mesh(new THREE.BoxGeometry(0.4, 0.28, 0.5), matte("#1d1a14"));
      cam.position.y = 1.4;
      cam.castShadow = true;
      const lens = new THREE.Mesh(new THREE.CylinderGeometry(0.09, 0.11, 0.2, 12), matte("#100e0a"));
      lens.rotation.x = Math.PI / 2;
      lens.position.set(0, 1.4, 0.32);
      const rec = new THREE.Mesh(
        new THREE.SphereGeometry(0.03, 8, 8),
        new THREE.MeshStandardMaterial({ color: "#ff3b30", emissive: "#ff3b30", emissiveIntensity: 2 })
      );
      rec.position.set(0.14, 1.56, 0.1);
      rec.name = "recLight";
      trip.add(cam, lens, rec);
      trip.position.set(2.9, 0, 2.4);
      trip.rotation.y = -2.4;
      g.add(trip);
      // light panel
      const lightPanel = new THREE.Group();
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 1.8, 8), matte("#26231b"));
      pole.position.y = 0.9;
      const panel = new THREE.Mesh(
        new THREE.BoxGeometry(0.8, 0.6, 0.06),
        new THREE.MeshStandardMaterial({ color: "#fff7e8", emissive: "#ffedcc", emissiveIntensity: 1.3 })
      );
      panel.position.y = 1.85;
      lightPanel.add(pole, panel);
      lightPanel.position.set(-3, 0, 2.6);
      lightPanel.rotation.y = 0.7;
      g.add(lightPanel);
      break;
    }
    case "app": {
      // server rack with blinking LEDs
      const rack = new THREE.Group();
      const body = new THREE.Mesh(new THREE.BoxGeometry(0.9, 2.1, 0.7), matte("#26241c"));
      body.position.y = 1.05;
      body.castShadow = true;
      rack.add(body);
      for (let row = 0; row < 6; row++) {
        for (let col = 0; col < 3; col++) {
          const led = new THREE.Mesh(
            new THREE.BoxGeometry(0.06, 0.06, 0.02),
            new THREE.MeshStandardMaterial({
              color: col === 1 ? "#22c55e" : color,
              emissive: col === 1 ? "#22c55e" : color,
              emissiveIntensity: 1.5,
            })
          );
          led.position.set(-0.25 + col * 0.25, 0.4 + row * 0.3, 0.36);
          led.name = "led";
          led.userData.blink = { speed: 1 + Math.random() * 4, offset: Math.random() * 10 };
          rack.add(led);
        }
      }
      rack.position.set(-3, 0, 2.4);
      g.add(rack);
      // whiteboard
      const board = new THREE.Mesh(new THREE.BoxGeometry(1.8, 1.1, 0.06), matte("#e8e6df"));
      board.position.set(2.8, 1.3, 2.9);
      board.rotation.y = -0.4;
      board.castShadow = true;
      const scribble = new THREE.Mesh(
        new THREE.PlaneGeometry(1.5, 0.8),
        new THREE.MeshStandardMaterial({ color: "#cfd8e3", emissive: color, emissiveIntensity: 0.12 })
      );
      scribble.position.set(2.77, 1.32, 2.86);
      scribble.rotation.y = -0.4;
      g.add(board, scribble);
      break;
    }
    case "design": {
      // drafting table
      const table = new THREE.Group();
      const top = new THREE.Mesh(new THREE.BoxGeometry(1.4, 0.06, 0.9), matte("#4b4435"));
      top.position.y = 0.95;
      top.rotation.x = -0.28;
      top.castShadow = true;
      const legGeo = new THREE.CylinderGeometry(0.035, 0.035, 0.95, 8);
      const l1 = new THREE.Mesh(legGeo, matte("#2c2820"));
      l1.position.set(-0.6, 0.47, 0.2);
      const l2 = new THREE.Mesh(legGeo, matte("#2c2820"));
      l2.position.set(0.6, 0.47, 0.2);
      const canvasPlane = new THREE.Mesh(
        new THREE.PlaneGeometry(1.1, 0.7),
        new THREE.MeshStandardMaterial({ color: "#f5f2ea", emissive: color, emissiveIntensity: 0.08 })
      );
      canvasPlane.position.set(0, 1.0, 0.02);
      canvasPlane.rotation.x = -0.28 - Math.PI / 2 + Math.PI / 2;
      canvasPlane.rotation.x = -1.28;
      table.add(top, l1, l2, canvasPlane);
      table.position.set(-2.9, 0, 2.5);
      table.rotation.y = 0.5;
      g.add(table);
      // swatch wall
      const swatchColors = ["#ec4899", "#f59e0b", "#10b981", "#38bdf8", "#8b5cf6", "#f43f5e"];
      for (let i = 0; i < 6; i++) {
        const sw = new THREE.Mesh(
          new THREE.BoxGeometry(0.34, 0.34, 0.04),
          matte(swatchColors[i], { emissive: swatchColors[i], emissiveIntensity: 0.25 })
        );
        sw.position.set(1.6 + (i % 3) * 0.5, 1.5 - Math.floor(i / 3) * 0.5, 3.1);
        sw.rotation.y = -0.25;
        g.add(sw);
      }
      break;
    }
    case "clients": {
      // sofa
      const sofa = new THREE.Group();
      const seat = new THREE.Mesh(new THREE.BoxGeometry(1.9, 0.4, 0.8), matte("#2f4a41"));
      seat.position.y = 0.3;
      seat.castShadow = true;
      const back = new THREE.Mesh(new THREE.BoxGeometry(1.9, 0.55, 0.22), matte("#2f4a41"));
      back.position.set(0, 0.62, -0.3);
      back.castShadow = true;
      const armL = new THREE.Mesh(new THREE.BoxGeometry(0.22, 0.55, 0.8), matte("#27403a"));
      armL.position.set(-0.95, 0.42, 0);
      const armR = new THREE.Mesh(new THREE.BoxGeometry(0.22, 0.55, 0.8), matte("#27403a"));
      armR.position.set(0.95, 0.42, 0);
      sofa.add(seat, back, armL, armR);
      sofa.position.set(0, 0, 2.6);
      g.add(sofa);
      // coffee table
      const ct = new THREE.Mesh(new THREE.CylinderGeometry(0.45, 0.4, 0.32, 16), matte("#3d382e"));
      ct.position.set(0, 0.16, 1.2);
      ct.castShadow = true;
      g.add(ct);
      // rug
      const rug = new THREE.Mesh(
        new THREE.CircleGeometry(1.5, 24),
        matte("#233029", { roughness: 1 })
      );
      rug.rotation.x = -Math.PI / 2;
      rug.position.set(0, 0.115, 1.6);
      rug.receiveShadow = true;
      g.add(rug);
      break;
    }
    case "studio": {
      // reception counter with a bell and a sign
      const counter = new THREE.Mesh(new THREE.BoxGeometry(3.4, 0.95, 0.7), matte("#3d382e"));
      counter.position.set(0, 0.6, 0.55);
      counter.castShadow = true;
      counter.receiveShadow = true;
      const top = new THREE.Mesh(
        new THREE.BoxGeometry(3.5, 0.06, 0.8),
        new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 0.7 })
      );
      top.position.set(0, 1.1, 0.55);
      const bell = new THREE.Mesh(new THREE.SphereGeometry(0.1, 12, 8, 0, Math.PI * 2, 0, Math.PI / 2), matte("#d9c27a", { roughness: 0.4 }));
      bell.position.set(1.0, 1.13, 0.55);
      g.add(counter, top, bell);
      // two visitor chairs
      for (const x of [-1.6, 1.6]) {
        const c = makeChair("#2a4fbf");
        c.position.set(x, 0.12, 2.6);
        g.add(c);
      }
      break;
    }
    case "media": {
      // ring light
      const ring = new THREE.Group();
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 1.6, 8), matte("#26231b"));
      pole.position.y = 0.8;
      const torus = new THREE.Mesh(
        new THREE.TorusGeometry(0.35, 0.05, 10, 32),
        new THREE.MeshStandardMaterial({ color: "#fff", emissive: "#fff3d6", emissiveIntensity: 1.6 })
      );
      torus.position.y = 1.75;
      ring.add(pole, torus);
      ring.position.set(-2.9, 0, 2.5);
      ring.rotation.y = 0.6;
      g.add(ring);
      // phone on mini tripod
      const phone = new THREE.Group();
      const pBody = new THREE.Mesh(new THREE.BoxGeometry(0.16, 0.32, 0.03), matte("#111"));
      pBody.position.y = 1.05;
      const pScreen = new THREE.Mesh(
        new THREE.PlaneGeometry(0.13, 0.27),
        new THREE.MeshStandardMaterial({ color: "#000", emissive: color, emissiveIntensity: 0.9 })
      );
      pScreen.position.set(0, 1.05, 0.017);
      const stick = new THREE.Mesh(new THREE.CylinderGeometry(0.02, 0.02, 0.9, 6), matte("#26231b"));
      stick.position.y = 0.45;
      phone.add(pBody, pScreen, stick);
      phone.position.set(2.9, 0, 2.5);
      phone.rotation.y = -0.5;
      g.add(phone);
      break;
    }
  }
  return g;
}