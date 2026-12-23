import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { DEPT_MAP, RECEPTION, STAGE_ROOMS } from "./departments";
import {
  AgentRig,
  getLabelTexture,
  makeAgent,
  makeChair,
  makeDeptProps,
  makeDesk,
  makeMonitor,
  makePlant,
  matte,
} from "./props";

export interface StudioSceneOptions {
  onDepartmentClick: (deptId: string) => void;
  onAgentClick: (agentId: string) => void;
  /** Start with the whole floor in view: the canvas is a panel, not the screen. */
  overview?: boolean;
  agents: { id: string; name: string; color: string; department: string; lead_of?: string | null }[];
  activeDepartments: string[];
}

export interface StudioSceneHandle {
  dispose: () => void;
  focusDepartment: (deptId: string | null) => void;
  setAgentWorking: (agentId: string, working: boolean) => void;
  setAgentMode: (agentId: string, mode: string) => void;
  setAgentLabel: (agentId: string, text: string | null) => void;
  setSelectedDepartment: (deptId: string | null) => void;
  setActiveDepartments: (ids: string[]) => void;
  /** Glides to a room (null: the whole floor). Used by the small live view. */
  follow: (deptId: string | null) => void;
}

interface RoomState {
  deptId: string;
  group: THREE.Group;
  floorMesh: THREE.Mesh;
  inlayMat: THREE.MeshStandardMaterial;
  screens: THREE.MeshStandardMaterial[];
  particles: { mesh: THREE.Mesh; speed: number; offset: number }[];
  label: THREE.Sprite;
}

interface AgentState {
  agentId: string;
  deptId: string;
  rig: AgentRig;
  baseY: number;
  baseX?: number;
  baseZ?: number;
  /** Where this agent walks to when working: the open floor in front of the room's props. */
  tx: number;
  tz: number;
  bubble?: THREE.Sprite;
  bubbleText?: string;
}

export function createStudioScene(
  container: HTMLElement,
  opts: StudioSceneOptions
): StudioSceneHandle {
  // ---------- renderer ----------
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.setSize(container.clientWidth, container.clientHeight);
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.15;
  container.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  scene.background = new THREE.Color("#17150f");
  scene.fog = new THREE.FogExp2("#17150f", 0.016);

  // ---------- camera ----------
  const frustum = 23;
  const aspect = container.clientWidth / container.clientHeight;
  const camera = new THREE.OrthographicCamera(
    (-frustum * aspect) / 2,
    (frustum * aspect) / 2,
    frustum / 2,
    -frustum / 2,
    0.1,
    200
  );
  camera.position.set(13, 17, 27);
  camera.lookAt(-5, 0, 6);

  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;
  controls.dampingFactor = 0.08;
  controls.minZoom = 0.55;
  controls.maxZoom = 2.6;
  controls.maxPolarAngle = 1.25;
  controls.minPolarAngle = 0.45;
  controls.enablePan = true;
  controls.panSpeed = 0.7;
  controls.target.set(-5, 0, 6);

  // ---------- lights ----------
  const hemi = new THREE.HemisphereLight(0xb9ad94, 0x2a2418, 0.55);
  scene.add(hemi);

  const key = new THREE.DirectionalLight(0xffe9cf, 1.5);
  key.position.set(14, 22, 10);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.camera.left = -22;
  key.shadow.camera.right = 22;
  key.shadow.camera.top = 22;
  key.shadow.camera.bottom = -22;
  key.shadow.camera.far = 60;
  key.shadow.bias = -0.0004;
  scene.add(key);

  const fill = new THREE.DirectionalLight(0x8f9bb0, 0.3);
  fill.position.set(-12, 10, -14);
  scene.add(fill);

  // ---------- ground platform ----------
  const platform = new THREE.Mesh(
    new THREE.BoxGeometry(34, 0.5, 34),
    matte("#201d16", { roughness: 0.95 })
  );
  platform.position.set(0, -0.25, 5);
  platform.receiveShadow = true;
  scene.add(platform);

  // subtle grid lines on the platform
  const grid = new THREE.GridHelper(34, 34, 0x39342a, 0x2c281f);
  grid.position.set(0, 0.011, 5);
  (grid.material as THREE.Material).transparent = true;
  (grid.material as THREE.Material).opacity = 0.35;
  scene.add(grid);

  // ---------- rooms ----------
  const rooms: RoomState[] = [];
  const interactive: THREE.Object3D[] = [];
  const agentStates: AgentState[] = [];
  const agentMeshToId = new Map<THREE.Object3D, string>();

  for (const dept of STAGE_ROOMS) {
    const room = new THREE.Group();
    room.position.set(dept.x, 0, dept.z);

    // floor tile
    const floor = new THREE.Mesh(new THREE.BoxGeometry(8, 0.12, 8), matte("#2a261d"));
    floor.position.y = 0.06;
    floor.receiveShadow = true;
    floor.userData.deptId = dept.id;
    room.add(floor);
    interactive.push(floor);

    // coloured inlay (clickable, highlights on hover)
    const inlayMat = new THREE.MeshStandardMaterial({
      color: dept.color,
      emissive: dept.color,
      emissiveIntensity: 0.12,
      roughness: 0.85,
      transparent: true,
      opacity: 0.9,
    });
    const inlay = new THREE.Mesh(new THREE.BoxGeometry(7.4, 0.05, 7.4), inlayMat);
    inlay.position.y = 0.135;
    inlay.receiveShadow = true;
    inlay.userData.deptId = dept.id;
    room.add(inlay);
    interactive.push(inlay);

    // walls: back (-z) and one side depending on column
    const wallMat = matte("#383329");
    const backWall = new THREE.Mesh(new THREE.BoxGeometry(8, 2.5, 0.22), wallMat);
    backWall.position.set(0, 1.25, -3.9);
    backWall.castShadow = true;
    backWall.receiveShadow = true;
    room.add(backWall);

    const sideX = dept.x <= 0 ? -3.9 : 3.9;
    const sideWall = new THREE.Mesh(new THREE.BoxGeometry(0.22, 2.5, 8), wallMat);
    sideWall.position.set(sideX, 1.25, 0);
    sideWall.castShadow = true;
    sideWall.receiveShadow = true;
    room.add(sideWall);

    // accent strip on wall tops
    const stripMat = new THREE.MeshStandardMaterial({
      color: dept.color,
      emissive: dept.color,
      emissiveIntensity: 0.9,
    });
    const backStrip = new THREE.Mesh(new THREE.BoxGeometry(8, 0.06, 0.24), stripMat);
    backStrip.position.set(0, 2.53, -3.9);
    room.add(backStrip);
    const sideStrip = new THREE.Mesh(new THREE.BoxGeometry(0.24, 0.06, 8), stripMat);
    sideStrip.position.set(sideX, 2.53, 0);
    room.add(sideStrip);

    // room light
    const roomLight = new THREE.PointLight(dept.color, 14, 11, 1.8);
    roomLight.position.set(0, 3.4, 0);
    room.add(roomLight);

    // desks + monitors + chairs (2 desks along the back wall)
    const screens: THREE.MeshStandardMaterial[] = [];
    const deskPositions: [number, number][] = [
      [-1.9, -2.4],
      [1.9, -2.4],
    ];
    for (const [dx, dz] of deskPositions) {
      const desk = makeDesk(dept.color);
      desk.position.set(dx, 0.12, dz);
      room.add(desk);

      const monitor = makeMonitor(dept.color);
      monitor.position.set(dx, 0.9, dz - 0.15);
      room.add(monitor);
      screens.push(monitor.userData.screenMat);

      const chair = makeChair(shade(dept.color, -0.35));
      chair.position.set(dx, 0.12, dz + 1.05);
      chair.rotation.y = Math.PI;
      room.add(chair);
    }

    // department props
    const props = makeDeptProps(dept.id, dept.color);
    room.add(props);

    // plant in the open corner
    const plant = makePlant();
    plant.position.set(dept.x <= 0 ? 3.1 : -3.1, 0.12, 3.1);
    room.add(plant);

    // floating label
    const labelMat = new THREE.SpriteMaterial({
      map: getLabelTexture(dept.name, dept.color),
      transparent: true,
      depthTest: false,
      toneMapped: false,
      fog: false,
    });
    const label = new THREE.Sprite(labelMat);
    label.scale.set(4.6, 1.15, 1);
    label.position.set(0, 3.6, 0);
    label.renderOrder = 10;
    room.add(label);

    // activity particles (visible when department has active work)
    const particles: { mesh: THREE.Mesh; speed: number; offset: number }[] = [];
    for (let i = 0; i < 4; i++) {
      const p = new THREE.Mesh(
        new THREE.SphereGeometry(0.055, 8, 8),
        new THREE.MeshBasicMaterial({ color: dept.color, transparent: true, opacity: 0.8 })
      );
      p.userData.particle = true;
      room.add(p);
      particles.push({ mesh: p, speed: 0.35 + Math.random() * 0.3, offset: Math.random() * 10 });
    }

    scene.add(room);
    rooms.push({ deptId: dept.id, group: room, floorMesh: floor, inlayMat, screens, particles, label });
  }

  // ---------- agents ----------
  // Desk slots per department: two desks per room; assign agents round-robin.
  const deskSlots: Record<string, [number, number][]> = {};
  for (const dept of STAGE_ROOMS) {
    deskSlots[dept.id] = [
      [dept.x - 1.9, dept.z - 1.35],
      [dept.x + 1.9, dept.z - 1.35],
      // overflow: standing next to the shared props, never on top of another agent
      [dept.x - 0.6, dept.z + 0.9],
      [dept.x + 0.6, dept.z + 0.9],
    ];
  }
  const slotUse: Record<string, number> = {};

  // Leads sit at the first desk of their room; operations staff work at the reception.
  const placed = [...opts.agents].sort((a, b) => Number(!!b.lead_of) - Number(!!a.lead_of));
  for (const agent of placed) {
    const dept = agent.lead_of === "studio" || agent.department === "operations" ? RECEPTION : DEPT_MAP[agent.department] ?? RECEPTION;
    const slots = deskSlots[dept.id];
    const idx = slotUse[dept.id] ?? 0;
    slotUse[dept.id] = idx + 1;
    const [sx, sz] = slots[idx % slots.length];

    const rig = makeAgent(agent.color);
    rig.group.position.set(sx, 0.12, sz);
    rig.group.rotation.y = Math.PI; // face the desk
    rig.group.userData.agentId = agent.id;
    scene.add(rig.group);

    // make every child mesh clickable -> agent
    rig.group.traverse((obj) => {
      if ((obj as THREE.Mesh).isMesh) {
        interactive.push(obj);
        agentMeshToId.set(obj, agent.id);
      }
    });

    // Leads wear a small nameplate so rooms read as inhabited by identifiable people.
    if (agent.lead_of) {
      const plate = new THREE.Sprite(new THREE.SpriteMaterial({ map: getLabelTexture(agent.name, agent.color), transparent: true, depthTest: false, toneMapped: false, fog: false }));
      plate.scale.set(2.1, 0.525, 1);
      plate.position.set(0, 1.55, 0);
      plate.renderOrder = 11;
      rig.group.add(plate);
    }

    const side = idx % 2 === 0 ? -1 : 1;
    agentStates.push({ agentId: agent.id, deptId: dept.id, rig, baseY: 0.12, tx: dept.x + side * 0.9, tz: dept.z + 1.25 + (idx % 3) * 0.25 });
  }

  // ---------- selection ring ----------
  const ringMat = new THREE.MeshBasicMaterial({
    color: "#ffffff",
    transparent: true,
    opacity: 0.55,
    side: THREE.DoubleSide,
  });
  const ring = new THREE.Mesh(new THREE.RingGeometry(3.6, 3.85, 48), ringMat);
  ring.rotation.x = -Math.PI / 2;
  ring.position.y = 0.16;
  ring.visible = false;
  scene.add(ring);

  // ---------- interaction ----------
  const raycaster = new THREE.Raycaster();
  const pointer = new THREE.Vector2();
  let hoveredDept: string | null = null;
  let selectedDept: string | null = null;
  let downPos: { x: number; y: number } | null = null;

  function setPointerFromEvent(e: PointerEvent) {
    const rect = renderer.domElement.getBoundingClientRect();
    pointer.x = ((e.clientX - rect.left) / rect.width) * 2 - 1;
    pointer.y = -((e.clientY - rect.top) / rect.height) * 2 + 1;
  }

  function pick(): { deptId: string | null; agentId: string | null } {
    raycaster.setFromCamera(pointer, camera);
    const hits = raycaster.intersectObjects(interactive, false);
    for (const hit of hits) {
      const obj = hit.object;
      const agentId = agentMeshToId.get(obj);
      if (agentId) return { deptId: null, agentId };
      const deptId = obj.userData.deptId;
      if (deptId) return { deptId, agentId: null };
    }
    return { deptId: null, agentId: null };
  }

  function onPointerMove(e: PointerEvent) {
    setPointerFromEvent(e);
    const { deptId, agentId } = pick();
    hoveredDept = deptId;
    renderer.domElement.style.cursor = deptId || agentId ? "pointer" : "grab";
  }

  function onPointerDown(e: PointerEvent) {
    downPos = { x: e.clientX, y: e.clientY };
  }

  function onPointerUp(e: PointerEvent) {
    if (!downPos) return;
    const dx = e.clientX - downPos.x;
    const dy = e.clientY - downPos.y;
    downPos = null;
    if (Math.abs(dx) > 5 || Math.abs(dy) > 5) return; // was a drag
    setPointerFromEvent(e);
    const { deptId, agentId } = pick();
    if (agentId) {
      opts.onAgentClick(agentId);
      return;
    }
    if (deptId) {
      selectedDept = deptId;
      const dept = DEPT_MAP[deptId];
      ring.visible = true;
      ring.position.set(dept.x, 0.16, dept.z);
      opts.onDepartmentClick(deptId);
    }
  }

  renderer.domElement.addEventListener("pointermove", onPointerMove);
  renderer.domElement.addEventListener("pointerdown", onPointerDown);
  renderer.domElement.addEventListener("pointerup", onPointerUp);

  // ---------- resize ----------
  function onResize() {
    const w = container.clientWidth;
    const h = container.clientHeight;
    if (w === 0 || h === 0) return;
    renderer.setSize(w, h);
    const a = w / h;
    camera.left = (-frustum * a) / 2;
    camera.right = (frustum * a) / 2;
    camera.top = frustum / 2;
    camera.bottom = -frustum / 2;
    camera.updateProjectionMatrix();
  }
  const resizeObserver = new ResizeObserver(onResize);
  resizeObserver.observe(container);

  // ---------- animation ----------
  let lastTime = performance.now();
  let elapsed = 0;
  let raf = 0;
  let activeSet = new Set(opts.activeDepartments);
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  // The small live view glides between rooms; the full stage is moved by hand.
  const WHOLE = { x: 0, z: 5 };
  let goal: { x: number; z: number; zoom: number } | null = null;
  const fit = () => Math.min(0.72, (0.56 * container.clientWidth) / Math.max(1, container.clientHeight));
  let touched = 0;
  controls.addEventListener("start", () => { goal = null; touched = performance.now(); });
  controls.addEventListener("change", () => { touched = Math.max(touched, performance.now() - 400); });
  if (opts.overview) {
    // In a small panel the people matter more than the furniture.
    renderer.toneMappingExposure = 1.7;
    for (const a of agentStates) {
      a.rig.group.scale.setScalar(1.5);
      // The room says who leads it when you open it; here only what someone is doing is written.
      a.rig.group.children.forEach((c) => { if ((c as THREE.Sprite).isSprite) c.visible = false; });
    }
    for (const r of rooms) r.label.scale.multiplyScalar(1.55);
    controls.minZoom = 0.3;
    camera.position.x += WHOLE.x - controls.target.x;
    camera.position.z += WHOLE.z - controls.target.z;
    controls.target.set(WHOLE.x, 0, WHOLE.z);
    goal = { ...WHOLE, zoom: fit() };
    camera.zoom = goal.zoom;
    camera.updateProjectionMatrix();
  }

  function animate() {
    raf = requestAnimationFrame(animate);
    const now = performance.now();
    // This stage stays open all day beside local models: draw as often as something needs it.
    const lively = agentStates.some((a) => a.rig.working || !["idle", "sleeping"].includes(a.rig.mode));
    const gap = document.hidden ? 1000 : now - touched < 1500 || hoveredDept ? 15 : lively ? 32 : 110;
    if (now - lastTime < gap) return;
    const dt = Math.min(0.1, (now - lastTime) / 1000);
    lastTime = now;
    // Reduced motion: the clock stops, so working agents keep a static halo but nothing loops.
    if (!reduceMotion.matches) elapsed += dt;
    const t = elapsed;

    // agents idle / working
    for (const st of agentStates) {
      const { rig, baseY } = st;
      st.baseX ??= rig.group.position.x;
      const ph = rig.phase;
      const m = rig.working ? "working" : rig.mode;
      let speed = 2, amp = 0.025, yaw = Math.sin(t * 0.7 + ph) * 0.25, pitch = 0, dx = 0;
      let aL = -0.7 + Math.sin(t * 1.5 + ph) * 0.06, aR = -0.7 + Math.sin(t * 1.5 + ph + 0.8) * 0.06;
      let halo = false, haloColor: string | number = rig.homeColor, haloSpeed = 1.5;
      switch (m) {
        case "sleeping": speed = 0.7; amp = 0.008; yaw = 0; pitch = 0.75; aL = aR = -0.05; break;
        case "waking": speed = 3; amp = 0.05; yaw = Math.sin(t * 2 + ph) * 0.3; pitch = -0.15; aL = aR = -2.4 + Math.sin(t * 5 + ph) * 0.2; break;
        case "inspecting": speed = 4; amp = 0.03; dx = Math.sin(t * 0.9 + ph) * 0.45; yaw = Math.sin(t * 2.2 + ph) * 0.6; aL = -0.9; aR = -0.9 + Math.sin(t * 3 + ph) * 0.2; halo = true; haloColor = 0x38bdf8; break;
        case "working": speed = 6; amp = 0.045; aL = -0.7 + Math.sin(t * 14 + ph) * 0.25; aR = -0.7 + Math.sin(t * 14 + ph + 1.5) * 0.25; halo = true; break;
        case "thinking": speed = 1.5; amp = 0.02; pitch = 0.15; yaw = Math.sin(t * 0.8 + ph) * 0.35; aR = -2.0 + Math.sin(t * 1.2 + ph) * 0.05; halo = true; haloColor = 0xa78bfa; haloSpeed = 0.8; break;
        case "waiting": speed = 1.2; amp = 0.015; yaw = Math.sin(t * 0.9 + ph) * 0.7; aL = aR = -0.15; break;
        case "reviewing": speed = 2; amp = 0.02; pitch = 0.4; yaw = Math.sin(t * 0.6 + ph) * 0.15; aL = -1.0 + Math.sin(t * 2 + ph) * 0.1; aR = -0.9; halo = true; haloColor = 0x34d399; haloSpeed = 0.6; break;
        case "asking": speed = 3; amp = 0.03; yaw = 0; aR = -2.7 + Math.sin(t * 6 + ph) * 0.35; halo = true; haloColor = 0xfbbf24; haloSpeed = 2.5; break;
        case "ready": speed = 5; amp = 0.1; yaw = 0; aL = aR = -2.5 + Math.sin(t * 4 + ph) * 0.15; halo = true; haloColor = 0x4ade80; break;
        case "failed": speed = 2; amp = 0.01; yaw = Math.sin(t * 18 + ph) * 0.4; pitch = 0.5; aL = aR = -0.1; halo = true; haloColor = 0xf87171; haloSpeed = 0.5; break;
      }
      // Agents who are busy leave the desk now and then: walk to the open floor, work there, walk back.
      st.baseZ ??= rig.group.position.z;
      const busyMode = rig.working || m === "working" || m === "inspecting" || m === "thinking" || m === "reviewing";
      let walkK = 0, walking = false, face = Math.PI, heading = 0;
      if (busyMode) {
        const cyc = (t + ph * 2) % 14;
        const sm = (x: number) => x * x * (3 - 2 * x);
        if (cyc >= 7 && cyc < 9) { walkK = sm((cyc - 7) / 2); walking = true; heading = 1; }
        else if (cyc >= 9 && cyc < 11.5) { walkK = 1; face = 0; }
        else if (cyc >= 11.5 && cyc < 13.5) { walkK = 1 - sm((cyc - 11.5) / 2); walking = true; heading = -1; }
      }
      const ox = st.baseX + (st.tx - st.baseX) * walkK, oz = st.baseZ + (st.tz - st.baseZ) * walkK;
      if (walking) {
        const vx = (st.tx - st.baseX) * heading, vz = (st.tz - st.baseZ) * heading;
        face = Math.atan2(vx, vz);
        speed = 11; amp = 0.07;
        aL = -0.4 + Math.sin(t * 11 + ph) * 0.7;
        aR = -0.4 - Math.sin(t * 11 + ph) * 0.7;
        yaw = 0; halo = false;
      } else if (walkK === 1) {
        speed = 3; amp = 0.03;
        aR = -1.9 + Math.sin(t * 3 + ph) * 0.35;
        aL = -0.5;
        yaw = Math.sin(t * 1.4 + ph) * 0.5;
      }
      let dyaw = face - rig.group.rotation.y;
      dyaw = Math.atan2(Math.sin(dyaw), Math.cos(dyaw));
      rig.group.rotation.y += dyaw * Math.min(1, dt * 8);
      rig.group.position.z = oz;
      rig.group.position.y = baseY + Math.abs(Math.sin(t * speed + ph)) * amp;
      rig.group.position.x = ox + dx;
      rig.armL.rotation.x = aL;
      rig.armR.rotation.x = aR;
      rig.head.rotation.y = yaw;
      rig.head.rotation.x = pitch;
      rig.halo.visible = halo;
      if (halo) {
        const mat = rig.halo.material as THREE.MeshStandardMaterial;
        mat.color.set(haloColor);
        mat.emissive.set(haloColor);
        rig.halo.position.y = 1.28 + Math.sin(t * 3) * 0.05;
        rig.halo.rotation.z = t * haloSpeed;
      }
    }

    // screen flicker; screens in a room with a working agent burn brighter and faster
    const busyRooms = new Set(agentStates.filter((a) => a.rig.working || ["working", "inspecting", "reviewing", "thinking"].includes(a.rig.mode)).map((a) => a.deptId));
    for (const room of rooms) {
      const busy = busyRooms.has(room.deptId);
      room.screens.forEach((mat, i) => {
        mat.emissiveIntensity = busy
          ? 0.85 + Math.abs(Math.sin(t * (6 + i * 1.3) + i)) * 0.35
          : 0.5 + Math.abs(Math.sin(t * (2.2 + i * 0.7) + i)) * 0.22;
      });
      // hover / selection glow on inlay
      const target =
        room.deptId === selectedDept ? 0.5 : room.deptId === hoveredDept ? 0.3 : 0.12;
      room.inlayMat.emissiveIntensity += (target - room.inlayMat.emissiveIntensity) * Math.min(1, dt * 10);

      // particles
      const active = activeSet.has(room.deptId) || busyRooms.has(room.deptId);
      for (const p of room.particles) {
        p.mesh.visible = active;
        if (!active) continue;
        const cycle = (t * p.speed + p.offset) % 3;
        p.mesh.position.set(
          Math.sin(p.offset * 7) * 2.2,
          0.4 + cycle,
          Math.cos(p.offset * 5) * 2.2
        );
        (p.mesh.material as THREE.MeshBasicMaterial).opacity = Math.max(0, 0.85 - cycle * 0.3);
      }

      // What someone is doing matters more than the name of the room, and they would overlap.
      room.label.visible = !agentStates.some((a) => a.deptId === room.deptId && a.bubble?.visible);
      // label gentle bob
      room.label.position.y = (opts.overview ? 5 : 3.6) + Math.sin(t * 1.2 + room.group.position.x) * 0.06;
    }

    // floating cubes in game lab + blinking LEDs in app factory
    scene.traverse((obj) => {
      if (obj.name === "floatCube" && obj.userData.float) {
        obj.position.y = obj.userData.float.base + Math.sin(t * obj.userData.float.speed + obj.userData.float.offset) * 0.18;
        obj.rotation.y = t * 0.8 + obj.userData.float.offset;
        obj.rotation.x = t * 0.5;
      } else if (obj.name === "led" && obj.userData.blink) {
        const on = Math.sin(t * obj.userData.blink.speed + obj.userData.blink.offset) > -0.2;
        (obj as THREE.Mesh).visible = on;
      } else if (obj.name === "recLight") {
        (obj as THREE.Mesh).visible = Math.sin(t * 2.5) > 0;
      }
    });

    if (goal) {
      const k = Math.min(1, dt * 3);
      const mx = (goal.x - controls.target.x) * k, mz = (goal.z - controls.target.z) * k;
      controls.target.x += mx;
      controls.target.z += mz;
      camera.position.x += mx;
      camera.position.z += mz;
      camera.zoom += (goal.zoom - camera.zoom) * k;
      camera.updateProjectionMatrix();
    }
    controls.update();
    renderer.render(scene, camera);
  }
  animate();

  // ---------- handle ----------
  return {
    dispose() {
      cancelAnimationFrame(raf);
      resizeObserver.disconnect();
      renderer.domElement.removeEventListener("pointermove", onPointerMove);
      renderer.domElement.removeEventListener("pointerdown", onPointerDown);
      renderer.domElement.removeEventListener("pointerup", onPointerUp);
      controls.dispose();
      renderer.dispose();
      if (renderer.domElement.parentElement === container) {
        container.removeChild(renderer.domElement);
      }
    },
    follow(deptId) {
      const d = deptId ? STAGE_ROOMS.find((r) => r.id === deptId) : null;
      goal = d ? { x: d.x - 0.9, z: d.z - 0.9, zoom: Math.min(2.3, fit() * 3.8) } : { ...WHOLE, zoom: fit() };
    },
    focusDepartment(deptId) {
      if (!deptId) {
        controls.target.set(0, 0, 3);
        return;
      }
      const dept = DEPT_MAP[deptId];
      if (dept) controls.target.set(dept.x, 0.5, dept.z);
    },
    setAgentWorking(agentId, working) {
      const st = agentStates.find((a) => a.agentId === agentId);
      if (st) st.rig.working = working;
    },
    setAgentLabel(agentId, text) {
      const st = agentStates.find((a) => a.agentId === agentId);
      if (!st || st.bubbleText === (text ?? undefined)) return;
      st.bubbleText = text ?? undefined;
      if (!text) {
        if (st.bubble) st.bubble.visible = false;
        return;
      }
      if (!st.bubble) {
        st.bubble = new THREE.Sprite(new THREE.SpriteMaterial({ transparent: true, depthTest: false, toneMapped: false, fog: false }));
        if (opts.overview) st.bubble.scale.set(3.4, 0.85, 1);
        else st.bubble.scale.set(2.4, 0.6, 1);
        st.bubble.position.set(0, 2.1, 0);
        st.bubble.renderOrder = 12;
        st.rig.group.add(st.bubble);
      }
      (st.bubble.material as THREE.SpriteMaterial).map = getLabelTexture(text, st.rig.homeColor as string);
      (st.bubble.material as THREE.SpriteMaterial).needsUpdate = true;
      st.bubble.visible = true;
    },
    setAgentMode(agentId, mode) {
      const st = agentStates.find((a) => a.agentId === agentId);
      if (st) st.rig.mode = mode;
    },
    setActiveDepartments(ids) {
      activeSet = new Set(ids);
    },
    setSelectedDepartment(deptId) {
      selectedDept = deptId;
      if (!deptId) {
        ring.visible = false;
        return;
      }
      const dept = DEPT_MAP[deptId];
      if (dept) {
        ring.visible = true;
        ring.position.set(dept.x, 0.16, dept.z);
      }
    },
  };
}

// darken/lighten a hex color by amount (-1..1)
function shade(hex: string, amount: number): string {
  const c = new THREE.Color(hex);
  const hsl = { h: 0, s: 0, l: 0 };
  c.getHSL(hsl);
  c.setHSL(hsl.h, hsl.s, Math.max(0, Math.min(1, hsl.l + amount)));
  return `#${c.getHexString()}`;
}