import { joinLines, parseRoadLines } from './render/roadmesh';
import './boot';
import '@fontsource/im-fell-english-sc';
import '@fontsource/im-fell-english';
import '@fontsource/im-fell-english/400-italic.css';
import '@fontsource/alegreya-sans/400.css';
import '@fontsource/alegreya-sans/500.css';
import '@fontsource/alegreya-sans/700.css';
import './ui/style.css';
import './ui/mobile.css';
import { sceneIsStill, skipFrame } from './idle';
import { attackTargetsFromLog, keepLiving, sanitizeOrders, type ArmyOrders } from './armyorders';
import { clockGap, owe, ticksThisFrame } from './clock';
import { initViewport, viewW, viewH, keepSizeForKeyboard } from './viewport';
import { initDevice, deviceClass, touchDefaults, touchLimits, isTouchDevice } from './device';
import { seedMobilePrefs, initMobileUi } from './ui/mobile';
{ const c = initDevice(); if (c !== 'desktop') seedMobilePrefs(c === 'phone'); initViewport(); }   // marks <body> as mobile/phone/tablet before the interface is built (the stylesheet follows those classes)
import * as THREE from 'three';
import init, { World, Ai, natural_river_level, effect_radii, tier_pace_of, beds_of, amenities_flat, station_of, forester_zone_of, flammability_of, upgrade_cost_flat, road_resurface_cost_flat, village_sites, tunnels_flat, footprint_of, door_info, warm_navigation_step, world_restore, terrain_land_rows, trees_in_rows, trees_in_row_count, state_hash_part_names, rules_fingerprint, ledger_extra_names, military_upgrades, honour_opinion } from './wasm/game_core.js';
import { icon, unitIcon, type IconName } from './ui/icons';
import { CommandScreen } from './ui/commandscreen';
import { CompanyControl, type CoBattle, type CoOrder } from './companyui';
import { parseLedger, steadyRate, EXTRA_INFO, fmtRate } from './flowrate';
import { parseRows, parseTotals, stepWant, parseProductionProblems, productionProblemText } from './workview';
import { HighlightState, addCatalogKinds, stockSources, mergeSources, summarize, kindLine, tierText, STRIDE, ST_WAIT, ST_EXHAUSTED, ST_FULL, ST_RESERVE } from './stockhighlight';
import { CATS, DEPOSIT, EVENT_TEXT, PLACE_ERRORS, RES, resIcon, STATUS, defs, FOCI, CHARTERS, TITLES, tierName, KIND_ICON, units, NOPAD, PEN_SPACING, bosses, LEVEL_TOOL, PLANT_TOOL, PAINT_TOOL, CHOICES, CROWN_REASONS, WANT_LICENCE } from './data';
import { PaintTool } from './painttool';
import { GrassTufts } from './render/grasstufts';
import { BATTLE_STRIDE, parseBoss, bossLine, bossTitle, hpFraction, raidAnnouncement, lairAnnouncement, reportBoss, reportLine } from './bosses';
import { PenPreview, BoxGhost, type PenLook, type OBox } from './render/pen';
import { linkWalls, TOWER_REACH, GATE_HALF, towerBaseHalf, TOWER_FLOOR } from './render/wallgraph';
import { WALL_THICK, towerTrim } from './render/walls';
import { WALL_TOP } from './render/wallposts';
import { AnchorGhost, anchorShape, doorInWorld } from './render/anchorghost';
import { SelectionMark } from './render/selection';
import { connectedWalls, planUpgrade } from './multiselect';
import { piecesAlong } from './wallbrush';
import { WallDesigner, WALL_KIND, CROSSBOW_UNIT, garrisonReason, sentence, crossbowCost as crossbowCostOf } from './walldesign';
import { anchorOf, relocate, BUILDINGS, RUINS, type Anchor } from './selkeep';
import { RadiusRings } from './render/coverage';
import { parseRadii, describe as describeRadii, uncoveredByWells, wallsOutOfReach, withBolts, FX_FIRE_FULL, FX_FIRE_HALF, FX_SHOOT, type Radius } from './coverage';
import { OVER_WATER_KINDS } from './render/ringheight';
import { buildShowroom } from './render/showroom';
import { settings, onSettings, pixelRatio, wantAntialias, setSettings, playerChoseSettings, type Settings } from './settings';
import { rendererName, isSoftwareRenderer, isIntegratedGpu } from './gpucheck';
import { auditModel, setNightLight, warmBuildingMaterials } from './render/buildings';
import { subdivide, curve, type Pt } from './roadtool';
import { LEVEL_SIZES, DEFAULT_LEVEL_SIZE, nextLevelSize, LEVEL_AUTO, LEVEL_HEIGHT_STEP, clampLevelHeight, levelHeightLabel, levelWork, isEarthwork } from './leveltool';
import { LEVEL_HEIGHT } from './net/validate';
import { SHAPES, isFigure, figureOutline, samplePath, snap45, rotOf, closesPath, type Shape, type P } from './penshapes';
import { WorldShips } from './render/ships';
import { Terrain, HALF, STEP, NV, EAST_X0, EAST_COLS } from './render/terrain';
import { Atmosphere } from './render/sky';
import { cloudShadows } from './render/groundtex';
import { Birds } from './render/birds';
import { FallingLeaves } from './render/leaves';
import { Rain } from './render/rain';
import { Mist } from './render/mist';
import { installGrade, gradeInstalled } from './render/look';
import { PostChain } from './render/post';
import { autumnCover, autumnUniform, rainAt, snowCover, snowUniform, wetUniform } from './render/snow';
import { CameraRig, fingerLike } from './render/camera';
import { Forest } from './render/trees';
import { buildModel, Effects, type BuildingModel, type VillageView } from './render/buildings';
import { Deposits } from './render/deposits';
import { Camps, PLACE_RADIUS } from './render/camps';
import { depositLabel, depositPanel, parseBuildingDeposit } from './depositinfo';
import { Crowd } from './render/crowd';
import { Travellers, type TVillage } from './render/travellers';
import { JK, GIFT, arrivedText } from './render/journey';
import { Effects2, EffectView } from './render/fx';
import { freeze } from './render/static';
import { Wildlife } from './render/wildlife';
import { UI, esc, toggleFullscreen } from './ui/ui';
import { modals } from './ui/modal';
import { keys, digitOf, prettyKey, type Action } from './keys';
import { Perf } from './perf';
import { VERSION } from './version';
import type { ArmyRouteRequest, MarchPreviewRequest } from './march-planner.worker';
import { Sound } from './audio';
import { listen } from './soundscape';
import { Minimap, type MapVillage } from './ui/minimap';
import { Tunnels } from './render/tunnels';
import { startAgentBridge } from './agent';
import { cachedRect, nearestWithin, TOUCH_DRAG_PIXELS } from './render/camerafx';
import { paintFlag } from './ui/flagdesigner';
import { keyNames } from './ui/ui';
import { loadFlag, packFlag, unpackFlag, randomFlag, hasSavedFlag, drawFlag, type Flag } from './flag';
import { territoryOutline } from './render/border';
import { showChoice } from './ui/choicebox';
import { showPopulationInfo } from './ui/hudinfo';
import { applyCmd, attackUnits, stepTo, validSavedLog } from './commands';
import { upgradeRefusal } from './upgradetext';
import { initStack } from './ui/stack';
import { initBackNav, standardLayers } from './ui/backnav';
import { saveStore, migrateSave, writePending, takePending, pendingKey, saveIsOlderMap, type SaveData } from './savestore';
import { replayInSlices, warmNavigationInSlices, collectInSlices } from './loader';
import { resumeFromCheckpoint, checksum, loadCheckpoint, saveCheckpoint, deleteCheckpoint, type Checkpoint } from './checkpoint';
import type { ReplicaReplayReply, ReplicaReplayRequest } from './replica-replay.worker';
import { GOALS, countsOf } from './goals';
import { Ledger } from './ledger';
import { dayPhase, DAY_TICKS } from './daycycle';
import { cleanWorld, hashSeed, inviteLink, withWorld } from './worldname';
import { VillageWatch, stewardRisks, type StewardAction, type StewardMode } from './steward';
import { Tutorial } from './tutorial';
import { REALM_LESSONS, realmActionChapter, realmAvailable, realmDay, realmUnlockText, type RealmChapter } from './realm-guide';
import { Replay } from './replay';
import { ReplicaTrack, ResyncPolicy, SYNC_PROTOCOL, describe, sameBuild, isNewerBuild, type Verdict } from './net/sync';
import { APP_ID, BUILD_TIME, deployedBuild, isOutdated, mayReload, reloadUrl, whenCalm } from './update';
import { showReplayBar, type ReplayBar } from './replayui';
// (the model and showcase villages and photo mode are loaded when first used, not with the game: audit 2026-12-09 B3)
import { studyLock, ARMY_STUDIES, type Study } from './research';
import { compassWord } from './ui/compass';
const GOLD = 8;   // the gold store (catalog GD)
const IRON = 6;   // iron ingots (catalog IR)
import { bribeOffer, bribeToast, bribeRefusal } from './bribe';
import { roleOf, actionsFor, foeFocus, foeTarget, foeCentroid, edgeArrow, shouldAutoJump, foeNear, sallyUnits, newlyLent, drawnUp, isLent, DB_UP, DB_MANUAL_DOWN } from './defence';
import { arrivalTime, crossingSummary, marchDestination, FIRST_STANCE, objectiveName, orderPins, parseRaidObjective, type BattlePin, type RaidObjective } from './battlefield';
import { Identity, Room, tagOf, type Cmd, type Signed, type Hello } from './net/p2p';
import { aiKey, aiName, pickLayouts, pickSites, raidRequests } from './pve';
import { cleanName, parseCmd, Sequence } from './net/validate';
import { restartCmd, rebaseLog, restartBlocker, validArchive, type Archive, type Facts } from './restart';
import { saveKept, loadKept, deleteKept } from './checkpoint';
import { Village, type Shared } from './village';
import { parseManor, manorHtml, villeinsAmong, villagerFor, nearestTown, manorEventText, type Reclaim, type TownHeld } from './manor';
import { PathLine, STATE_TEXT } from './render/field';
import { ArmyPicker } from './render/armypick';
import { PIGSTY, isLivestockPen } from './pasture';

await init();

const radii = defs.map(d => d.r);
/** How much room a building takes at a tier (the core's rule: grander buildings spread out as they are upgraded). */
const footprint = (kind: number, tier: number) => footprint_of(kind, tier);
const sound = new Sound();
const nextFrame = () => new Promise<void>(r => setTimeout(r, 20));
/** Game ticks per real second at 1x. Half a tick per second keeps the pace of the village calm and readable. */
const TICK_RATE = 0.5;
const watch = new VillageWatch();
const params = new URLSearchParams(location.search);
/** Handles for tests and the browser console (window.__game): only on this computer or with ?debug=1, never in a shared build by default. */
const DEBUG_HOOKS = import.meta.env.DEV || ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname) || params.has('debug');
const NAMES = ['Aldric', 'Beatrix', 'Cedric', 'Dunstan', 'Eleanor', 'Fulk', 'Godric', 'Hawise', 'Isolde', 'Jocelin', 'Leofric', 'Matilda', 'Osric', 'Rowena', 'Wulfric'];

const ui: UI = new UI({
  restartInfo: () => restartInfo(), restartRun: () => restartVillage(), restartRestore: () => restoreArchivedVillage(),
  start: (w, n, pve) => startGame(w, n, !!pve),
  select: k => selectKind(k === selectedKind ? null : k),
  act: a => onAct(a),
  upgradeHover: on => showUpgradeOutline(on),
  stockHover: (res, sign) => stockHover(res, sign),
  stockInfo: (res, sign) => stockInfo(res, sign),
  stockGo: (res, sign, kind) => stockGo(res, sign, kind),
  setWorkers: (idx, n) => setWorkers(idx, n),
  workAll: a => workAll(a),
  setReserves: (grain, wood) => setReserves(grain, wood),
  villagers: () => { const rows = lv.people.roster(), v = villeinsAmong(rows.map(r => r.id), lv.world.manor_flat()[0], manorSalt()); return { rows: rows.map(r => ({ ...r, status: v.has(r.id) ? 'villein' : 'free tenant' })), sheltering: lv.people.hidden }; },
  followVillager: id => followVillager(id),
  goBuilding: i => { const f = lv.world.buildings_flat(); rig.focus(f[i * STRIDE + 2], f[i * STRIDE + 3]); selectBuilding(i); },
  goHome: () => { if (showroom) toggleShowroom(); rig.stopFollowing(); rig.focus(lv.ox, lv.oz, 75); },
  speed: n => setSpeed(n),
  steward: action => stewardAction(action),
  toggleResources: () => toggleResources(),
  toggleCoverage: () => toggleCoverage(),
  muster: u => doMuster(u, true),
  detAction: (a, id) => detAction(a, id),
  toggleMute: () => { sound.setMuted(!sound.muted); ui.setMuteIcon(sound.muted); },
  setVolume: v => sound.setVolume(v),
  muteHidden: on => sound.setMuteHidden(on),
  audioPrefs: () => ({ volume: sound.volume, muteHidden: sound.muteHidden }),
  minimapClick: (x, z) => rig?.focus(x, z),
  train: (k, n) => doTrain(k, n),
  untrain: (k, n) => doUntrain(k, n),
  research: id => doResearch(id),
  bridgeShortcuts: on => { if (replay?.target === lv) { updateHud(); return; } lv.world.army_set_bridge_shortcuts(on); void commit({ op: 'armybridge', kind: Number(on) }); },
  attack: (key, u) => doAttack(key, u),
  attackSelected: key => doAttackSelected(key),
  assistSelected: key => void doAssistSelected(key),
  askHelp: key => askForHelp(key),
  recallAid: key => recallAid(key),
  guestsHome: key => { const r = rivals.get(key); if (r) sendGuestsHome(r, false); },
  trade: (key, action, res, amount, escort) => doTrade(key, action, res, amount, escort),
  watch: key => startReplay(key),
  focusPeer: key => { if (key === 'crown') { rig.focus(2300, 0, 260); return; } const r = rivals.get(key); if (r) rig.focus(r.village.ox, r.village.oz, 80); },
  cheat: (a, x, y) => doCheat(a, x, y),
  copyLink: () => navigator.clipboard?.writeText(inviteLink(location.href, worldName)),
}, cleanWorld(params.get('world')), localStorage.getItem('flanders:name') ?? NAMES[Math.floor(Math.random() * NAMES.length)]);

// interface sounds
document.addEventListener('click', e => { if ((e.target as HTMLElement)?.closest?.('button,.card,.chip,.tab')) sound.click(); });
let lastHover: Element | null = null;
// a mouse or trackpad only: Safari fires mouseover for every tap as well, which played the hover blip on top of the click sound on phones and tablets
document.addEventListener('pointerover', e => { if (e.pointerType !== 'mouse') return; const t = (e.target as HTMLElement)?.closest?.('.btn,.card,.tab,.chip,.pbtn'); if (t && t !== lastHover) { lastHover = t; sound.hover(); } else if (!t) lastHover = null; });

// ---------- game state ----------
let worldName = 'flanders', seedBig = 1n, started = false;
/** A PVE game: two villages run by the computer instead of other players (see docs/PVE.md, web/src/pve.ts). It has its own save and never joins the shared room. */
let pveMode = false;
/** Computer villages are present in every game, shared worlds included (they are simulated on this computer only; other players do not see them). */
let computerVillages = false;
installGrade();   // the colour grade goes into the shader library before any material compiles (see render/look.ts)
let post!: PostChain;
let grass: GrassTufts | null = null;
/** Flocks crossing the sky by day (birds.ts). */
let birds: Birds | null = null;
/** Leaves falling round the camera in autumn (leaves.ts). */
let leaves: FallingLeaves | null = null;
/** Showers (rain.ts; when, from snow.ts's rainAt). */
let rain: Rain | null = null;
/** Morning mist over the low ground (mist.ts). */
const mist = new Mist();
/** (the profiler) whether cloud shadows are drawn and the wear map is kept: the performance monitor switches them off to measure what they cost. */
let cloudLayer = true, wearLayer = true;
let renderer!: THREE.WebGLRenderer, scene!: THREE.Scene, terrain!: Terrain, forest!: Forest, atmo!: Atmosphere, rig!: CameraRig;
let bigMap!: Minimap;
let penPreview!: PenPreview;
/** The short spans of wall that close up to a tower or gate dropped onto a wall run (see `wallSnap`), and the wall designer's ghost of a stair flight. */
let snapGhost!: PenPreview, stairGhost!: BoxGhost;
/** The size of the building being placed (its model's bounding box, unturned): the pen draws houses, farms and gardens as footprints this big. */
let ghostBox: { w: number; d: number; h: number; ox: number; oz: number } | null = null;
/** The Paint Ground tool (painttool.ts). */
const paintTool = new PaintTool({
  pick: e => terrain.pick(pointerRay(e).ray),
  heightAt: (x, z) => terrain.heightAt(x, z),
  origin: () => ({ x: lv.ox, z: lv.oz }),
  yaw: () => rig.yaw,
  paint: (kind, dx, dy, hw, hh, r) => lv.world.paint_ground(kind, dx, dy, hw, hh, r),
  commit: c => { void commit(c); },
  painted: () => syncPaint(),
  hint: (text, bad) => ui.hint(text, bad),
  get ring() { return ghostRing; },
  get outline() { return penPreview.line; },
  error: () => sound.error(),
  place: () => sound.place(2),
});
let moatWidth = 0;   // 0..7: how broad the moat you dig is (the R key changes it)
let penStart: { x: number; z: number } | null = null;   // the wall pen: where the stroke began
let penShape: Shape = 'line';                            // what the pen draws: a line, a path of corners, or a ready-made figure
let roadPts: P[] = [], roadLastClick = 0;                  // the road tool: the points clicked so far
let penPath: P[] = [];                                   // the corners clicked so far in path mode
let penLastClick = 0;                                    // when the last corner was clicked (a quick second click finishes the path)
let tunnels!: Tunnels;
let camps!: Camps, deposits!: Deposits, minimap!: Minimap, effects!: Effects, crowd!: Crowd, fx!: Effects2, wildlife!: Wildlife, shared!: Shared;
let lv!: Village;                           // your village
/** The Crown's royal city in the Royal March (docs/FEUDAL-PLAN.md 3.4.7): a world of its own that the rules lay out the same on every page, built after the page has
 *  loaded (`setupRoyal`). Nobody plays it and it never builds: it is not stepped. Null until it is built. */
let royal: Village | null = null;
const ROYAL_NAME = 'the Royal City', ROYAL_COLOR = 0xd4af37, CROWN_TAG = -1;
/** The ground the royal city's world shapes (its moat, mound and terraces, and the bridge-head by the royal bridge): [x0, z0, x1, z1]. */
const ROYAL_BOX = [1660, -470, 2740, 470] as const;
interface Rival {
  key: string; peerId: string; name: string; site: number; village: Village; online: boolean; sync: string; tick: number; broken?: boolean; log: Cmd[];
  /** A village run by the computer (PVE): its world is stepped here every tick, together with the controller that plays it. */
  ai?: Ai;
  /** The bookkeeping that tells whether this copy still matches the owner's village (net/sync.ts), and what the game is doing about it. */
  track: ReplicaTrack; policy: ResyncPolicy;
  versionOk: boolean;                          // false: they run other simulation rules, so their history cannot be judged here
  state: 'ok' | 'resyncing' | 'failed';
  confirming: boolean;                         // their history was just asked for and replayed: the next comparison says whether that helped
  forked: boolean;                             // our own army fought in this copy (an away village): it no longer follows their history
  liar: boolean;                               // we corrected the loot they claimed, so this copy differs from theirs on purpose
  desyncs: number; resyncs: number; lastDiag: string; bigJumpAt: number; failedAt: number;
  loadSeq?: number; loading?: boolean;         // a history is being replayed into a fresh copy in slices (newest wins); the old copy waits meanwhile
  /** Their commands changed the village (and its ground) since its scene was last refreshed: see flushRivals. */
  dirty?: boolean; dirtyTerrain?: boolean; flushedAt?: number; groundAt?: number;
  /** A command since the last flush may have changed what syncFull rebuilds (buildings, roads, walls, the flag): see LIGHT_OPS. */
  dirtyFull?: boolean;
  cacheDue?: boolean;                          // a rebuilt copy that is kept in this browser once a hash confirms it
  /** The connection to them: the round trip in ms, how it is doing, and (while they are gone) the timer that tells the player they left (a short break is not worth a message). */
  ping?: number | null; link?: 'good' | 'weak' | 'lost'; leftTimer?: number; leftTold?: boolean;
}
const tutorial = new Tutorial();
tutorial.setKeys(a => { const b = keys.binds[a as Action]; return b && b.length ? b.slice(0, 2).map(k => prettyKey(k)).join(' / ') : a; });
keys.onChange(() => tutorial.refresh());
const ledger = new Ledger();               // what battles really gave (see ledger.ts)
const rivals = new Map<string, Rival>();    // by public key
const byPeer = new Map<string, string>();   // peerId -> pub
let sites: { x: number; z: number }[] = [];
let mySite = 0, myName = 'Traveller';
let perf!: Perf;
/** The planting brush: its radius (the R key cycles it); and the forester whose planting zone is being picked on the map. */
let plantR = 4, zoneIdx: number | null = null;
/** Building kinds the Library's panel and the HUD look for (catalog.rs). */
const LIBRARY_KIND = 51, BARRACKS_KIND = 19;
/** The building whose rally point is being picked on the map: 0 the barracks, 1 the castle. */
let rallyPick: number | null = null;
let levelR = DEFAULT_LEVEL_SIZE, levelCode = 99, levelH = LEVEL_AUTO, earthworkH = LEVEL_AUTO, levelHintKey = '', levelDisc!: THREE.Mesh;
let selectedKind: number | null = null, rot = 0, ghost: THREE.Group | null = null, ghostCode = 99;
let selectedIdx: number | null = null;
/** What the selected building, ruin and group are, so the selection stays on them when the lists shift (selkeep.ts, audit A1). Null: take it afresh from the index. */
let selAnchor: Anchor | null = null, ruinAnchor: Anchor | null = null, multiAnchors: (Anchor | null)[] = [];
let selRing!: SelectionMark, growRing!: SelectionMark; const blockRings: SelectionMark[] = [];
/** The border of the land you hold: the outline of the union of a patch round every building (not a circle). */
const borderRing = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: 0xffd34d, transparent: true, opacity: 0.6 }));
borderRing.frustumCulled = false; let borderKey = '';
let speed = 1, acc = 0, showDeposits = false;
const rates = new Array(RES.length).fill(0);   // steady net rate of each resource per day (from the core's ledger: see flowrate.ts)
let LEDGER_EXTRAS: string[] = [];
const depLabels: HTMLElement[] = [];
/** A copy out of the core that changes only when the world ticks, read at most once per tick (and at least every quarter second, so a command applied while
 *  paused still shows) per world, however many labels, arrows and maps ask for it in a frame. Each call into the core copies the whole array. */
function perTick<T>(read: (w: World) => T) {
  const cache = new WeakMap<World, { tick: bigint; at: number; v: T }>();
  return (w: World): T => {
    const tick = w.tick(), now = performance.now(), c = cache.get(w);
    if (c && c.tick === tick && now - c.at < 250) return c.v;
    const v = read(w); cache.set(w, { tick, at: now, v }); return v;
  };
}
const battleUnits = perTick(w => w.battle_units_flat());
const detsNow = perTick(w => w.det_flat());
const depositsNow = perTick(w => ({ flat: w.deposits_flat(), asleep: w.deposits_asleep() }));
const buildingsNow = perTick(w => w.buildings_flat());
/** What the minimap last drew of each village (see mapV in the frame loop). */
const mapCache = new WeakMap<Village, { f: Float32Array; color: string; name: string; entry: MapVillage }>();
/** The explored map changes only as the world ticks (armies and the border reach new ground): read once a tick, not four times a second. */
const exploredNow = (() => { const cache = new WeakMap<World, { tick: bigint; v: Uint8Array }>(); return (w: World) => { const t = w.tick(), c = cache.get(w); if (c && c.tick === t) return c.v; const v = w.explored_flat(); cache.set(w, { tick: t, v }); return v; }; })();
const hallLabels = new Map<string, HTMLElement>();
let pathLine!: PathLine;
/** Ordering the companies of a battle about (companyui.ts). */
let coCtl!: CompanyControl;
let selectedDet: number | null = null;
let selectedRuin: number | null = null;
const attackTargets = new Map<number, string>();   // field army id -> the rival it is marching on
let ghostRing!: THREE.Mesh, builderRangeRing!: THREE.Mesh, previewKey = '', previewKey2 = '', anchorGhost: AnchorGhost | null = null, anchorKey = '', lastGhostE: { clientX: number; clientY: number } | null = null;
let placedPointer: { dx: number; dy: number } | null = null;
let touchPlacement: { x: number; z: number } | null = null;
let touchInput = document.body.classList.contains('mobile');   // on a phone or tablet the hints talk about taps from the start, not after the first touch

/** Bumped whenever the map generator changes: every world gets a fresh map and old saves are discarded. */
const MAP_VERSION = 7;
/** The map layout comes from the world name plus this salt. It stays at 3 (the layout of the earlier maps that players liked) even when MAP_VERSION moves on; change it only to deliberately roll new continents. */

// ---------- commands, saving, networking ----------
let identity!: Identity;
let room: Room | null = null;
const myLog: Signed[] = [];
let cmdN = 0, sendChain: Promise<void> = Promise.resolve(), saveTimer = 0;
/** How many commands of our history other players replay, and whether we have used testing tools (their effects cannot be replayed). Both go out with every hash so copies can tell what to expect. */
let sharedCount = 0, usedTools = false, myRules = '';
/** How many times this village was restarted (the epoch of the history we hold: see restart.ts) and when the last time was (wall clock, for the cooldown). */
let myEpoch = 0, lastRestartAt: number | null = null, restarting = false;
const isTool = (op: string) => op === 'cheat' || op === 'flatten' || op === 'demo';
/** What the saved history looks like to the others. */
const countShared = (log: { cmd: Cmd }[]) => { let n = 0; for (const e of log) if (isTool(e.cmd.op)) usedTools = true; else n++; return n; };
const myTag = () => tagOf(identity.pub);
const slot = params.get('player') ?? ''; // lets several players share one browser profile (testing)
let resetting = false;   // set while the full reset is wiping the saves, so nothing writes them back
const saveKey = () => `flanders:save:v${MAP_VERSION}:${worldName}${pveMode ? ':pve' : ''}${slot ? ':' + slot : ''}`;
const checkpointKey = () => saveKey() + ':checkpoint';
let commitsInFlight = 0;   // commands applied to the world that are not in the saved history yet (they wait for their signature): no checkpoint while there are any
let lastCheckpointAt = 0;

/** Keep the whole state of your village, so that the next visit does not replay a long history (see checkpoint.ts). Only when the world is exactly what the saved history gives. */
function checkpoint(force = false) {
  if (resetting || !lv || replay?.target === lv || commitsInFlight > 0 || !myLog.length || !myRules) return;
  const now = performance.now();
  if (!force && now - lastCheckpointAt < 45_000) return;
  lastCheckpointAt = now;
  savePveVillages();
  try { const bytes = lv.world.snapshot(); saveCheckpoint(checkpointKey(), { meta: { rules: myRules, v: SYNC_PROTOCOL, site: mySite, epoch: myEpoch, cmds: myLog.length, lastCmd: myLog[myLog.length - 1].cmd, tick: Number(lv.world.tick()), savedAt: Date.now(), hash: String(lv.world.state_hash()), sum: checksum(bytes) }, bytes }); } catch (e) { console.warn('Could not write a checkpoint.', e); }
}
// maps made by older generators are gone: their saved villages would not fit the new terrain, so they are removed. Only *older* ones: a save of a newer map version
// belongs to a newer build (this page may be an old copy still in a cache, or an old tab), and deleting it would lose the player's village (audit A3).
try { for (const k of Object.keys(localStorage)) if (saveIsOlderMap(k, MAP_VERSION)) localStorage.removeItem(k); } catch { /* storage blocked */ }
void saveStore.keys().then(ks => { for (const k of ks) if (saveIsOlderMap(k, MAP_VERSION)) void saveStore.remove(k); });

/** Record a command that was already applied to your own village: sign it, save it and tell everyone. */
async function commit(cmd: Omit<Cmd, 'tick' | 'n'>) {
  if (replay?.target === lv) return;   // watching your own history: the village on screen is a replay, not the game
  const full: Cmd = { ...cmd, tick: Number(lv.world.tick()), n: cmdN++, ...(myEpoch > 0 ? { e: myEpoch } : {}) };
  if (isTool(cmd.op)) usedTools = true; else sharedCount++;
  const signing = identity.sign(full);
  commitsInFlight++; unsigned.push(full);
  sendChain = sendChain.then(async () => {
    try {
      const s = await signing;
      myLog.push(s); unsigned.splice(unsigned.indexOf(full), 1);
      room?.broadcastCmd(s);
      save();
    } finally {
      commitsInFlight--;
      if (document.hidden && commitsInFlight === 0) { clearTimeout(saveTimer); writeSave(); }
    }
  });
  await sendChain;
}

function save() {
  if (replay?.target === lv) return;   // the village on screen is a replay: never write it over the real save
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(writeSave, 400);
}
/** Applied to the village but not signed yet (see commit). A pagehide keeps them, with the signed commands not yet stored, for the next visit (savestore.ts). */
const unsigned: Cmd[] = [];
/** How many commands of myLog the save store is known to hold. */
let storedN = 0, saveFailTold = 0;
function saveFailed(why: string) {
  console.warn(`Could not save your village: ${why}`);
  const now = Date.now(); if (now - saveFailTold < 60_000) return; saveFailTold = now;
  ui.toast('Your village could not be saved (the browser\'s storage is full or blocked). Download a backup from Settings and free some space.', 'bad');
}
function writeSave() {
  if (resetting || replay?.target === lv || commitsInFlight > 0) return;
  const d: SaveData = { site: mySite, name: myName, log: myLog.slice(), savedAt: Date.now(), tick: Number(lv.world.tick()), steward: watch.mode, paused: speed === 0, v: SYNC_PROTOCOL, rules: myRules, epoch: myEpoch, restartedAt: lastRestartAt, orders: armyOrders() };
  if (saveStore.broken) {   // no IndexedDB here: the whole history in localStorage, as before
    try { localStorage.setItem(saveKey(), JSON.stringify(d)); storedN = d.log.length; } catch (e) { saveFailed((e as Error)?.name || 'localStorage refused it'); }
    return;
  }
  const key = saveKey();
  void saveStore.write(key, d).then(ok => {
    if (!ok) { saveFailed('IndexedDB refused the write'); return; }
    storedN = d.log.length;
    if (!document.hidden && storedN === myLog.length && !unsigned.length) { try { localStorage.removeItem(pendingKey(key)); } catch { /* blocked */ } }
  });
}
/** The page is going away: what the store does not have yet is put where a pagehide can still write synchronously. */
function savePending() { if (!resetting && replay?.target !== lv && lv) writePending(localStorage, saveKey(), Math.min(storedN, myLog.length), myLog, unsigned); }

const siteOrigin = (i: number) => ({ x: Math.round(sites[i].x), z: Math.round(sites[i].z) });
const claimedSites = () => new Set([...rivals.values()].map(r => r.site));

function pickSite() {
  const taken = claimedSites();
  for (let i = 0; i < sites.length; i++) if (!taken.has(i)) return i;
  return 0;
}

/** Rebuild your village at another site from your signed history (used when two players picked the same spot). */
function moveToSite(i: number) {
  mySite = i; const o = siteOrigin(i), keep = Number(lv.world.tick());
  const w = World.new_legacy(seedBig, o.x, o.z);
  for (const s of myLog) { const c = JSON.parse(s.cmd) as Cmd; stepTo(w, c.tick); applyCmd(w, c); }
  stepTo(w, keep);
  lv.setWorld(w);
  terrain.resetPads(); for (const r of rivals.values()) refreshTerrain(r.village.world);
  refreshTerrain(w); lv.syncFull(); rig.focus(o.x, o.z); save(); room?.announce();
}

/** A replica of another player's village threw while applying their commands. A trap inside the wasm core leaves that copy unusable, so stop listening to it
 *  (it is rebuilt from their next history) instead of letting a bad message break the whole game. */
function quarantine(r: Rival, e: unknown) {
  console.warn('A rival village could not be replayed; ignoring it until it sends a fresh history.', e);
  r.broken = true; r.sync = 'broken';
  try { r.village.setWorld(World.new_legacy(seedBig, siteOrigin(r.site).x, siteOrigin(r.site).z)); r.village.syncFull(); } catch { /* keep the old copy */ }
  startResync(r, 'the copy could not be replayed'); updatePeers();
}

// ---------- keeping the copies of other villages in step (the rules are in net/sync.ts) ----------
let PART_NAMES: string[] = [];

// ---------- copies of other villages kept in this browser between visits ----------
// Replaying another player's whole history from the first day takes a long while for a big village. The last copy we built is kept in IndexedDB as a checkpoint,
// with the same safety checks as your own (same rules, site and epoch, the same command at the same place in their history, the bytes and the state hash intact),
// so next time their village shows up at once and only the commands since are replayed. Their history stays the truth: a copy that does not fit is thrown away.
const rivalCacheKey = (pub: string) => 'flanders:rival:' + worldName + ':' + pub;
const cmdText = (c: Cmd) => JSON.stringify(c);
const rivalNow = (r: Rival, cmds: Cmd[]) => ({ rules: myRules, v: SYNC_PROTOCOL, site: r.site, epoch: Sequence.epochOf(cmds) });
/** The cached copy as a world, when it belongs to (a start of) this history; null otherwise. */
function restoreRivalCopy(cp: Checkpoint | null, r: Rival, cmds: Cmd[]): World | null {
  const k = cp?.meta.cmds ?? 0;
  if (!cp || !Number.isInteger(k) || k < 1 || k > cmds.length) return null;
  const history: { cmd: string; tick: number }[] = new Array(k);
  history[k - 1] = { cmd: cmdText(cmds[k - 1]), tick: cmds[k - 1].tick };   // (only the last command it applied is compared)
  return resumeFromCheckpoint(cp, rivalNow(r, cmds), history, b => world_restore(b));
}
/** Keep this copy for next time. Only a copy their own hash has confirmed ("in sync"): not one being rebuilt, broken, fought in, corrected, or not yet compared. */
function saveRivalCopy(r: Rival) {
  if (r.loading || r.broken || r.forked || r.liar || r.state !== 'ok' || r.sync !== 'in sync ✓' || !r.versionOk || !r.log.length || replay?.target === r.village) return;
  try {
    const w = r.village.world, last = r.log[r.log.length - 1];
    if (Number(w.tick()) < last.tick || r.track.count !== r.log.length) return;   // (a command in the log that the copy has not applied)
    const bytes = w.snapshot();
    r.cacheDue = false;
    void saveCheckpoint(rivalCacheKey(r.key), { meta: { ...rivalNow(r, r.log), cmds: r.log.length, lastCmd: cmdText(last), tick: Number(w.tick()), savedAt: Date.now(), hash: String(w.state_hash()), sum: checksum(bytes) }, bytes });
  } catch { /* storage full or blocked: the history alone still works, only slower */ }
}

/** Replay `cmds` onto a world (a snapshot, or a fresh village) in a worker: the snapshot bytes of the result. Null when the worker could not run; throws when the replay failed. */
function replayInWorker(o: { x: number; z: number }, snapshot: Uint8Array | undefined, cmds: Cmd[], cancelled: () => boolean): Promise<Uint8Array | null> {
  let worker: Worker;
  try { worker = new Worker(new URL('./replica-replay.worker.ts', import.meta.url), { type: 'module' }); } catch { return Promise.resolve(null); }
  return new Promise((resolve, reject) => {
    const done = () => { clearInterval(poll); worker.terminate(); };
    const poll = setInterval(() => { if (cancelled()) { done(); resolve(null); } }, 250);   // (a newer history arrived: stop this one; the caller sees it is cancelled)
    worker.onmessage = ({ data }: MessageEvent<ReplicaReplayReply>) => { done(); if (data.ok) resolve(data.bytes); else reject(new Error(data.error)); };
    worker.onerror = e => { e.preventDefault(); done(); resolve(null); };   // (the worker could not start: replay here instead)
    const msg: ReplicaReplayRequest = { seed: seedBig, ox: o.x, oz: o.z, snapshot: snapshot?.slice(), cmds };
    worker.postMessage(msg);
  });
}

/** Rebuild a copy from a history (theirs, as they sent it or as we kept it). */
async function loadReplica(r: Rival, cmds: Cmd[]) {
  r.log = cmds.slice();
  if (replay?.target === r.village) return;   // being watched: the replay shows their history; it is rebuilt from r.log when you leave
  const seq = r.loadSeq = (r.loadSeq ?? 0) + 1, n = cmds.length;
  const cancelled = () => r.loadSeq !== seq || replay?.target === r.village;
  const stop = () => { if (r.loadSeq === seq) r.loading = false; };
  r.loading = true;
  try {
    const o = siteOrigin(r.site);
    // a copy kept from an earlier visit: show it at once (their village as it was then) while the commands since are replayed
    // (not when re-syncing: the copy went wrong, and the kept one may be where it went wrong. Then it is thrown away and their history is replayed from the first day.)
    let start: Uint8Array | undefined, from = 0;
    const resync = r.state !== 'ok' || r.confirming;
    if (resync) await deleteCheckpoint(rivalCacheKey(r.key));
    const cp = resync ? null : await loadCheckpoint(rivalCacheKey(r.key));
    if (cancelled()) return stop();
    const shown = restoreRivalCopy(cp, r, cmds);
    if (shown) {
      start = cp!.bytes; from = cp!.meta.cmds;
      shown.take_shots(); shown.take_events();
      r.village.setWorld(shown); refreshTerrain(shown); r.village.syncFull(); r.village.markCaughtUp(); r.village.afterTick(); r.village.markCaughtUp();
      console.info(`${r.name}'s village was restored from this browser (${from} of ${n} commands); replaying the rest.`);
    }
    // the replay runs in a worker, at full speed and without slowing the game down; if no worker can run, here, a few milliseconds at a time
    const bytes = await replayInWorker(o, start, cmds.slice(from), cancelled);
    if (cancelled()) return stop();
    let w = bytes ? world_restore(bytes) : undefined;
    if (!w) {
      w = (start && world_restore(start)) || undefined;
      if (!w) { w = World.new_legacy(seedBig, o.x, o.z); from = 0; }
      const res = await replayInSlices(w, cmds.slice(from), applyCmd, 0, { cancelled });
      if (!res.ok) return stop();
    }
    w.take_shots(); w.take_events();
    for (const c of r.log.slice(n)) { stepTo(w, c.tick); applyCmd(w, c); }   // (commands that arrived while it was replaying)
    r.loading = false;
    r.village.setWorld(w); r.tick = Number(w.tick()); r.broken = false; r.forked = false; r.liar = false;
    r.track.reset(r.log.map(c => c.op), Sequence.epochOf(r.log)); if (r.versionOk && r.state === 'ok' && r.sync !== 'in sync ✓') r.sync = 'syncing…';
    refreshTerrain(w); r.village.syncFull(); r.village.markCaughtUp(); r.village.afterTick(); r.village.markCaughtUp(); updatePeers();
    r.cacheDue = true;   // kept once their next hash confirms it (see judged)
  } catch (e) { if (r.loadSeq === seq) r.loading = false; quarantine(r, e); }
}

/** Bring a copy to a tick for a comparison. A stranger's hash must not be able to make us run a copy far ahead over and over, so big jumps are rationed. */
function advanceReplica(r: Rival, tick: number): boolean {
  if (tick - Number(r.village.world.tick()) > 300) { const now = performance.now(); if (now - r.bigJumpAt < 3000) return false; r.bigJumpAt = now; }
  return r.village.advanceTo(tick);
}

/** Bring the scenes of other villages up to date after their commands: at most every 400 ms per village, and their ground at most once a second. */
/** Rival commands that change nothing syncFull rebuilds (trade, diplomacy, armies on the move, training, research): the per-tick afterTick() covers what they
 *  do show. Any op not listed here (including new ones) still gets the full rebuild. */
const LIGHT_OPS: ReadonlySet<string> = new Set(['accept', 'arrive', 'ask', 'attack', 'battleorder', 'coorder', 'bribe', 'buy', 'caravan', 'carhome', 'choose', 'envoy', 'form', 'goods', 'halt', 'journey', 'march', 'marriage', 'merge', 'raid', 'rally', 'recall', 'recallaid', 'reinforce', 'research', 'reserve', 'retreat', 'return', 'sendaid', 'sendatk', 'split', 'train', 'treaty', 'turnback', 'untrain', 'visit', 'war', 'wild', 'realm', 'workers', 'heard', 'crown', 'manor', 'homage', 'bishop', 'fief', 'feudal_relatives', 'homage_epoch']);
function flushRivals(now: number) {
  for (const r of rivals.values()) {
    if (!r.dirty || r.loading || r.broken || replay?.target === r.village || now - (r.flushedAt ?? -1e9) < 400) continue;
    const ground = !!r.dirtyTerrain;
    if (ground && now - (r.groundAt ?? -1e9) < 1000) continue;
    r.dirty = false; r.flushedAt = now;
    try {
      if (ground) { r.dirtyTerrain = false; r.groundAt = now; refreshTerrain(r.village.world); }
      // the full rebuild (roads, road props, walls, props, the forest's clearings) only after a command that can change them; afterTick() refreshes the rest,
      // and itself rebuilds in full when the building count or the ground changed
      if (r.dirtyFull || ground) { r.dirtyFull = false; r.village.syncFull(); }
      r.village.afterTick();
    } catch (e) { quarantine(r, e); }
  }
}

function judged(r: Rival, v: Verdict | null) {
  if (!v) return;
  const before = r.sync;
  switch (v.kind) {
    case 'match':
      r.tick = Number(r.village.world.tick()); r.confirming = false; r.sync = 'in sync ✓';
      if (r.cacheDue) saveRivalCopy(r);
      if (r.state !== 'ok') { r.state = 'ok'; r.policy.reset(); ui.toast(`Back in sync with ${r.name}.`, 'good'); console.info(`Back in sync with ${r.name} at tick ${r.tick}.`); }
      break;
    case 'wait': if (r.sync !== 'in sync ✓') r.sync = 'syncing…'; break;
    case 'tools': r.sync = 'testing tools in use'; break;
    case 'mismatch': case 'lost': desynced(r, v); break;
    default: break;
  }
  if (r.sync !== before) updatePeers();
}

/** A copy disagrees with its owner. The owner is right (their village is the real one); ours is rebuilt from their history. */
function desynced(r: Rival, v: Verdict & { kind: 'mismatch' | 'lost' }) {
  const what = v.kind === 'mismatch' ? describe(v.diag) : `${v.missing} command${v.missing === 1 ? '' : 's'} never arrived`;
  if (r.state === 'ok') { r.desyncs++; console.warn(`Out of sync with ${r.name}: ${what}`, v); }
  r.lastDiag = what;
  if (r.state === 'failed') { if (performance.now() - r.failedAt > 300_000) { r.state = 'ok'; r.policy.reset(); } else return; }   // (told already; tries again every five minutes)
  if (r.confirming) { failSync(r, 'their history plays out differently here, so they are probably on another version of the game or using testing tools'); return; }
  startResync(r, what);
}

function startResync(r: Rival, why: string) {
  if (r.state === 'failed') return;
  const go = r.policy.ask(performance.now());
  if (go === 'stop') { failSync(r, 'it keeps going wrong'); return; }
  if (r.state === 'ok') ui.toast(`Re-syncing with ${r.name}…`, 'info');
  r.state = 'resyncing'; r.sync = 're-syncing…'; updatePeers();
  if (go === 'go') { r.resyncs++; console.info(`Re-syncing with ${r.name} (${why}).`); room?.requestLog(r.peerId); }
}

function failSync(r: Rival, why: string) {
  r.state = 'failed'; r.confirming = false; r.failedAt = performance.now(); r.sync = 'could not sync';
  ui.toast(`Could not sync with ${r.name}: ${why}. Their village may look a little different here.`, 'info');
  console.warn(`Could not sync with ${r.name}: ${why}. ${r.lastDiag}`); updatePeers();
}

/** The lines the performance panel (F3) shows about the sync with each player. */
function syncNotes(): string[] {
  const out = [`You: ${sharedCount} commands shared · build ${SYNC_PROTOCOL}/${myRules || '?'}${usedTools ? ' · testing tools used: others cannot replay those changes' : ''}`];
  for (const r of rivals.values()) {
    out.push(`${r.name}: ${r.sync}${r.ping != null ? ` · ${r.ping} ms` : ''}${r.link && r.link !== 'good' ? ` · link ${r.link}` : ''} · ${r.desyncs} desync${r.desyncs === 1 ? '' : 's'} · ${r.resyncs} re-sync${r.resyncs === 1 ? '' : 's'} · tick ${Number(r.village.world.tick())} · ${r.track.count} commands`);
    if (r.lastDiag) out.push(`  last: ${r.lastDiag}`);
  }
  return out;
}

let yielding = false;
/** Two tabs of one browser share a key and a saved village, so the game saw "Matilda 2" as the same player and put them on the same spot. One of the two tabs (the one with the larger
 *  connection id; both can tell) starts again with its own key and village (`?player=`) and joins by itself under the same name. */
function giveWayToOtherTab(otherPeer: string) {
  if (yielding || !room || !room.self || room.self < otherPeer) return;   // the other tab is the one that moves
  yielding = true;
  try { sessionStorage.setItem('flanders:autostart', JSON.stringify({ world: worldName, name: myName })); } catch { /* storage blocked: the player will press Enter again */ }
  ui.toast('Another tab in this browser is already playing as you. This tab starts its own village…', 'info');
  const u = new URL(location.href); u.searchParams.set('player', 'tab' + Math.random().toString(36).slice(2, 8));
  setTimeout(() => location.replace(u.toString()), 1800);
}

let updating = false;
/** A newer build exists (the site says so, or another player runs it): save, tell the player, and load it. A reload that did not help is not repeated (see update.ts). */
/** A fight is on at home, or one of our armies is fighting at another village: a reload now would lose its course. */
const inBattle = () => !!lv && (lv.world.battle_active() || awayFights.size > 0 || [...rivals.values()].some(r => r.village.world.battle_active() && r.village.world.battle_tag() === myTag()));
async function updateNow(why: string) {
  if (updating) return;
  updating = true;
  // never in the middle of a battle: the update waits until it is over (audit B8)
  await new Promise<void>(res => whenCalm(inBattle, res, () => ui.toast(`${why} It will load when the battle is over.`, 'info')));
  const d = await deployedBuild(fetch);
  let allowed = false;
  try { allowed = !!d && isOutdated(APP_ID, d) && mayReload(sessionStorage, d.id, Date.now()); } catch { allowed = !!d && isOutdated(APP_ID, d); }
  if (!allowed || !d) { updating = false; if (!d || !isOutdated(APP_ID, d)) ui.toast(`${why} Reload the page to get the latest version.`, 'info'); return; }
  ui.toast(`${why} Updating to the latest version in a few seconds…`, 'info');
  clearTimeout(saveTimer); try { writeSave(); checkpoint(true); } catch { /* the reload keeps what was saved before */ }
  setTimeout(() => location.replace(reloadUrl(location.href, d.id)), 4000);
}

/** Now and then (and whenever the page is shown again) ask the site which build is deployed. */
function startUpdateWatch() {
  // the offline copy for a home-screen app (public/sw.js): the page itself still comes from the network first, so this changes nothing about updates
  if (!import.meta.env.DEV && 'serviceWorker' in navigator && isSecureContext) navigator.serviceWorker.register('./sw.js').then(() => navigator.serviceWorker.ready).then(reg => {
    // what this page loaded before the worker was there is handed to it, so the very first visit is enough to start offline next time
    const urls = performance.getEntriesByType('resource').map(e => e.name).filter(u => u.startsWith(location.origin) && u.includes('/assets/'));
    reg.active?.postMessage({ keep: urls });
  }).catch(() => { /* not allowed here: the game works without it */ });
  const check = async () => { if (updating || document.hidden) return; if (isOutdated(APP_ID, await deployedBuild(fetch))) void updateNow('A newer version of the game is out.'); };
  setInterval(check, 5 * 60_000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) void check(); });
  setTimeout(check, 20_000);
}

function connect() {
  (window as unknown as { flandersSync: () => string[] }).flandersSync = syncNotes;   // for the console: how every copy of another village stands
  room = new Room(worldName, identity, (): Hello => ({ pub: identity.pub, site: mySite, name: myName, tick: Number(lv.world.tick()), world: worldName, v: SYNC_PROTOCOL, rules: myRules, b: BUILD_TIME }), () => myLog, {
    onStatus: s => ui.netStatus(s),
    onHello: (peerId, h) => {
      if (h.world !== worldName || h.site >= sites.length) return;
      if (h.pub === identity.pub) { giveWayToOtherTab(peerId); return; }   // another tab of this same browser: same key, same village, not a neighbour
      byPeer.set(peerId, h.pub);
      if (h.site === mySite && h.pub !== identity.pub) {
        // two villages on one spot: the player with the larger key moves out
        if (identity.pub > h.pub) { const free = [...Array(sites.length).keys()].find(i => i !== h.site && !claimedSites().has(i)); if (free !== undefined) moveToSite(free); }
        else { const r = rivals.get(h.pub); if (!r) { /* they will move; wait for their next hello */ } }
      }
      let r = rivals.get(h.pub);
      if (!r) {
        const o = siteOrigin(h.site);
        const village = new Village(World.new_legacy(seedBig, o.x, o.z), 'rival:' + h.pub, h.name, false, shared, 0xb03030); village.foeColor = foeColorOf;
        village.onReport = rep => onRivalReport(h.pub, rep);
        r = { key: h.pub, peerId, name: h.name, site: h.site, village, online: true, sync: 'syncing…', tick: 0, log: [], track: new ReplicaTrack(), policy: new ResyncPolicy(), versionOk: true, state: 'ok', confirming: false, forked: false, liar: false, desyncs: 0, resyncs: 0, lastDiag: '', bigJumpAt: 0, failedAt: 0 };
        rivals.set(h.pub, r); villagesChanged(); ui.toast(`${h.name} has joined the world.`, 'good');
        refreshTerrain(village.world); village.syncFull();
        chainTo(r);
      } else if (r.site !== h.site) {
        // they moved to another site: rebuild their replica there once their log arrives
        // (their history is the same, only the ground it stands on moved: replay what we have, and ask for it again to be sure)
        r.site = h.site; loadReplica(r, r.log); terrain.resetPads(); refreshAll(); room?.requestLog(peerId);
      }
      const wasAway = !r.online;
      r.peerId = peerId; r.online = true; r.name = h.name;
      if (r.leftTimer) { clearTimeout(r.leftTimer); r.leftTimer = 0; }   // a short break: nobody was told they had left, nobody needs telling they are back
      else if (r.leftTold) { r.leftTold = false; ui.toast(`${h.name} is back.`, 'good'); }
      if (wasAway && r.sync === 'away') r.sync = 'syncing…';
      const same = sameBuild({ v: h.v, rules: h.rules }, { v: SYNC_PROTOCOL, rules: myRules });
      const theirs = { v: h.v, rules: h.rules, b: h.b }, ours = { v: SYNC_PROTOCOL, rules: myRules, b: BUILD_TIME };
      if (!same && isNewerBuild(theirs, ours)) void updateNow(`${h.name} plays a newer version of the game.`);   // we are the one that is behind: everybody plays the latest
      if (!same && r.versionOk) { ui.toast(isNewerBuild(theirs, ours) ? `${h.name} plays a newer version of the game.` : `${h.name} plays an older version of the game and has been asked to update; their village may not look the same here until they do.`, 'info'); console.warn(`${h.name} runs another build (protocol ${h.v ?? 0}, rules ${h.rules || 'unknown'}; ours ${SYNC_PROTOCOL}, ${myRules}).`); }
      if (!same) r.sync = 'different game version'; else if (!r.versionOk) { r.sync = 'syncing…'; r.state = 'ok'; r.policy.reset(); }
      r.versionOk = same; updatePeers();
    },
    onLog: (peerId, cmds) => {
      const r = rivals.get(byPeer.get(peerId) ?? ''); if (!r) return;
      r.log = cmds.slice();
      if (replay?.target === r.village) return;   // being watched: the replay shows their history; it is rebuilt from r.log when you leave
      loadReplica(r, cmds);
      if (r.state === 'resyncing') r.confirming = true;   // we asked for this: the next comparison tells whether it helped
    },
    onCmd: (peerId, c) => {
      const r = rivals.get(byPeer.get(peerId) ?? ''); if (!r || r.broken) return;
      if (c.op === 'restart') { onRivalRestart(r, c); return; }
      if (r.log.length < 60000) r.log.push(c);
      if (replay?.target === r.village || r.loading) return;   // (while a copy is being rebuilt the new command waits in the log: the rebuilt copy plays it last)
      let sent: number[] | undefined;   // for a sendatk: the soldiers it really took out of the field on our copy
      try {
        if (c.op === 'return' && c.kind !== 1) {   // check an actual battle result against the defender's copy
          for (const o of rivals.values()) if (o !== r) o.village.advanceTo(c.tick);   // (your own village is live: it is already as far as it will get)
          const v = ledger.claim(tagOf(r.key), c.units, c.loot); c = { ...c, units: v.units, loot: v.loot };
          if (v.lied) { r.liar = true; r.sync = 'claimed false loot'; console.warn(`${r.name} reported loot or survivors that the battle did not give; the real result was used.`); }
        }
        if (!r.village.advanceTo(c.tick)) { startResync(r, 'a command far ahead of the copy'); return; }   // (never apply a command at the wrong tick)
        sent = applyCmd(r.village.world, c); r.track.applied(c.op);
        // the scene of their village is brought up to date at most a few times a second (flushRivals), not after every command: an autopilot sends many, and each
        // full refresh re-levels the whole village's ground and rebuilds its buildings and the forest. Every player paid that for every other village.
        r.dirty = true;
        if (c.op === 'place' || c.op === 'level' || c.op === 'paint' || c.op === 'demolish' || c.op === 'rebuild' || c.op === 'upgrade') r.dirtyTerrain = true;
        if (!LIGHT_OPS.has(c.op)) r.dirtyFull = true;
        r.tick = c.tick;
        if (c.op === 'battleorder' || c.op === 'coorder') battleBanner();
      } catch (e) { quarantine(r, e); return; }
      judged(r, r.track.recheck(r.village.world, PART_NAMES, t => advanceReplica(r, t), performance.now()));   // a hash that was waiting for this command can be judged now
      if (c.op === 'sendatk' && c.to === identity.pub) defendAgainst(r, sent);
      else if (c.op === 'refuse' && c.to === identity.pub) {
        if (returnRefusedArmy(c.units ?? [], r.key)) ui.toast('Your army returned. The village is away or already under attack.', 'info');
      }
      if (c.op === 'retreat' && c.to === identity.pub && lv.world.battle_retreat(tagOf(r.key))) { commit({ op: 'retreat', from: r.key, tag: tagOf(r.key) }); ui.toast(`${r.name} calls off the attack: the raiders are running.`, 'good'); lv.afterTick(); }
      if (c.op === 'battleorder' && c.to === identity.pub) {
        const tag = tagOf(r.key);
        if (lv.world.battle_order(tag, c.idx!, c.kind!, c.x ?? 0, c.y ?? 0)) void commit({ op: 'battleorder', from: r.key, tag, idx: c.idx, kind: c.kind, x: c.x, y: c.y });
      }
      if (c.op === 'coorder' && c.to === identity.pub) {   // the attacker orders one of its companies: our copy of the fight is the one that counts, so we apply it and sign it into our history
        const tag = tagOf(r.key), rot = c.rot ?? 0;
        if (lv.world.co_order(tag, c.idx!, c.kind!, c.x ?? 0, c.y ?? 0, c.angle ?? 0, rot & 255, rot >> 8)) void commit({ op: 'coorder', from: r.key, tag, idx: c.idx, kind: c.kind, x: c.x, y: c.y, angle: c.angle, rot });
      }
      if (c.op === 'sendaid' && c.to === identity.pub) void receiveAid(r, c, sent);
      else if (c.op === 'recallaid' && c.to === identity.pub) sendGuestsHome(r, true);
      else if (c.op === 'ask' && c.to === identity.pub) { ui.toast(`${r.name} asks you for help. Send soldiers to their village from the village list.`, 'info'); sound.alert(); }
      else if (c.op === 'host' && c.from === identity.pub) {
        if (sent?.[0] === 1) sendFeudal(r, 20, 0);
        ui.toast(`${r.name} let your soldiers in. They fight beside the defenders there.`, 'good');
      }
      else if (c.op === 'unhost' && c.to === identity.pub) { if (returnRefusedArmy(c.units ?? [], r.key)) ui.toast(`Your soldiers are home from ${r.name}.`, 'good'); }
      if (c.op === 'raid') ui.toast(`${r.name}'s village is under attack!`, 'info');
      if (c.to === identity.pub) onTrade(r, c, sent);
    },
    onHash: (peerId, msg) => {
      const r = rivals.get(byPeer.get(peerId) ?? ''); if (!r || r.broken || r.loading || replay?.target === r.village) return;
      if (!r.versionOk || r.forked || r.liar) return;   // these copies differ from theirs for a known reason: there is nothing to judge
      judged(r, r.track.judge(msg, r.village.world, PART_NAMES, t => advanceReplica(r, t), performance.now()));
    },
    onLeave: peerId => {
      const r = rivals.get(byPeer.get(peerId) ?? '');
      // (they may already be back on a new connection: only the connection they are on now counts)
      if (r && r.peerId === peerId) {
        r.online = false; r.sync = 'away'; r.ping = null;
        clearTimeout(r.leftTimer);
        r.leftTimer = window.setTimeout(() => { r.leftTimer = 0; r.leftTold = true; ui.toast(`${r.name} has left the world.`, 'info'); }, 8000);
      }
      byPeer.delete(peerId); updatePeers();
    },
    onLinks: links => {
      let changed = false;
      for (const l of links) {
        const r = l.pub ? rivals.get(l.pub) : undefined; if (!r || r.peerId !== l.peerId) continue;
        const ping = l.rtt === null ? null : Math.round(l.rtt);
        if (r.link !== l.state || Math.abs((r.ping ?? 0) - (ping ?? 0)) >= 20 || (r.ping == null) !== (ping == null)) { r.link = l.state; r.ping = ping; changed = true; }
      }
      if (changed) updatePeers();
    },
  });
}

/** The thump, dust and shake when something is built; heavier buildings land harder. */
function placedFx(kind: number, x: number, z: number, upgrade = false) {
  const wgt = defs[kind].weight;
  if (!upgrade) sound.place(wgt);
  for (let i = 0; i < 1 + Math.floor(wgt / 2); i++) fx.burst(x + (Math.random() - 0.5) * defs[kind].r, z + (Math.random() - 0.5) * defs[kind].r, false);
  if (!OVER_WATER_KINDS.has(kind) && kind !== 38) rig.shake(0.05 + wgt * 0.04);
  updateGoals();
}

// ---------- goals ----------
function updateGoals() {
  if (!lv) return;
  const c = countsOf(lv.world, rivals.size);
  ui.setGoals(GOALS.map(g => ({ text: g.text, detail: g.detail, done: g.ok(c) })));
  tutorial.update(c);
}

// ---------- restart: start the village again (the protocol is in docs/RESTART.md, the rules in restart.ts) ----------
const archiveKey = () => saveKey() + ':archive';
const soldiersOf = (w: World) => Array.from(w.army()).reduce((a, n) => a + n, 0);

/** What the restart dialog needs to know about the village as it stands. */
function restartFacts(): Facts {
  const w = lv.world, f = w.buildings_flat(); let edits = 0;
  for (let i = 0; i < f.length; i += 10) { const k = f[i]; if (k === 24 || k === 32 || k === 33 || k === 34) edits++; }
  return {
    replaying: replay?.target === lv, busy: commitsInFlight > 0 || restarting, battle: w.battle_active(),
    armiesAway: w.det_flat().length > 0 || Array.from(w.away()).some(n => n > 0),
    lastRestartAt, now: Date.now(),
    days: Math.floor(Number(w.tick()) / DAY_TICKS) + 1, buildings: w.building_count(), population: w.population(), soldiers: soldiersOf(w), terrainEdits: edits + (w.felled_flat().length > 0 ? 1 : 0),
  };
}

async function restartInfo() {
  const a = validArchive(await loadKept(archiveKey()));
  return { facts: restartFacts(), name: myName, archive: a ? { archivedAt: a.archivedAt, days: a.days, buildings: a.buildings } : null };
}

/** Put the screen back in step with a village that was just replaced from the inside (the same world object, a new life). */
function showFreshVillage() {
  lv.people.resetRoster();
  rig.stopFollowing();
  const o = siteOrigin(mySite);
  showWorld(lv, lv.world, true);
  deposits.sync(lv.world.deposits_flat(), lv.world.deposits_asleep()); deposits.attach(lv.world.buildings_flat());
  selectedIdx = null; selectedDet = null; selectedRuin = null; selectedPlace = null; visitOnArrival.clear(); joinUps.clear(); joinTries.clear(); crownMarch.clear(); selectKind(null); attackTargets.clear(); lentBridges = new Set();
  updateSelection(); updateHud(); updateGoals(); refreshAll();
  rig.focus(o.x, o.z, 75);
  for (const r of rivals.values()) chainTo(r);   // the invisible roads to the other villages went with the old village
}

/** The player pressed the red button. Resolves to null when the village has started again, or to what stopped it (nothing has changed then). */
async function restartVillage(): Promise<string | null> {
  const why = restartBlocker(restartFacts()); if (why) return why;
  restarting = true;
  try {
    await sendChain;
    if (commitsInFlight > 0) return 'Your village is still saving. Try again in a moment.';
    const w = lv.world, now = Date.now();
    // 1. keep the village that is about to go (one life: it replaces the one kept before). If it cannot be kept, nothing is done.
    const arch: Archive = { format: 'flanders-archive', version: 1, epoch: myEpoch, log: myLog.slice(), site: mySite, name: myName, savedAt: now, tick: Number(w.tick()), archivedAt: now, days: Math.floor(Number(w.tick()) / DAY_TICKS) + 1, buildings: w.building_count(), v: SYNC_PROTOCOL, rules: myRules };
    if (!(await saveKept(archiveKey(), arch))) return 'This browser would not keep a copy of your village (storage is full or blocked), so nothing was changed. Download a backup file first, or free some space.';
    // 2. the first command of the new epoch, signed; after this nothing can fail
    const epoch = myEpoch + 1, cmd: Cmd = { ...restartCmd(epoch), kind: 1 }, signed = await identity.sign(cmd);
    clearTimeout(saveTimer);
    myLog.length = 0; myLog.push(signed); cmdN = 1; sharedCount = 1; usedTools = false; myEpoch = epoch; lastRestartAt = now;
    applyCmd(w, cmd);   // the core starts the village again (World::restart)
    writeSave(); await deleteCheckpoint(checkpointKey());   // the checkpoint belonged to the old epoch
    room?.broadcastCmd(signed); room?.announce();
    showFreshVillage();
    ui.setFeudalDiplomacy(realmOpen('homage'));
    tutorial.start(0); updateGoals();
    ui.toast('Your village was pulled down. A new one begins on the same ground.', 'good');
    ui.log('You started the village again.', 'info', 0);
    return null;
  } finally { restarting = false; }
}

/** Bring back the village the last restart archived: it becomes the new epoch (re-signed with a fresh number), the village you have now is lost. */
async function restoreArchivedVillage(): Promise<string | null> {
  if (restarting) return 'Wait a moment.';
  const a = validArchive(await loadKept(archiveKey())); if (!a) return 'There is no archived village to bring back.';
  const why = restartBlocker({ ...restartFacts(), lastRestartAt: null }); if (why) return why;
  if (a.site !== mySite) return 'The archived village stood somewhere else on the map and cannot be brought back here.';
  if (!(await ui.confirm(`This brings back the village you pulled down (day ${a.days}, ${a.buildings} buildings). The village you have now is lost, and cannot be brought back. Other players see it replaced.`, 'Bring it back', 'Bring back the old village?'))) return 'Nothing was changed.';
  restarting = true;
  try {
    await sendChain;
    const old = validSavedLog(a.log).map(x => x.cmd);
    if (!old.length) return 'The archived history is damaged.';
    const cmds = rebaseLog(old, myEpoch + 1), signed: Signed[] = [];
    for (const c of cmds) signed.push(await identity.sign(c));
    // build it first, so that a village that cannot be played never replaces the one we have
    const o = siteOrigin(mySite), w = World.new_legacy(seedBig, o.x, o.z);
    const res = await replayInSlices(w, cmds, applyCmd, a.tick, {});
    if (!res.ok) return 'The archived village could not be rebuilt.';
    if (!w.estate_active()) {
      const rules: Cmd = { op: 'reserve', x: 0, y: 0, tick: Number(w.tick()), n: cmds.length, e: myEpoch + 1 };
      applyCmd(w, rules); cmds.push(rules); signed.push(await identity.sign(rules));
    }
    clearTimeout(saveTimer);
    myEpoch += 1; myLog.length = 0; myLog.push(...signed); cmdN = cmds.length; sharedCount = countShared(cmds.map(cmd => ({ cmd }))); lastRestartAt = null;
    lv.setWorld(w);
    writeSave(); await deleteCheckpoint(checkpointKey()); await deleteKept(archiveKey());
    room?.broadcastCmd(signed[0]); room?.announce(); room?.pushLog();
    showFreshVillage();
    ui.toast('The old village is back.', 'good');
    return null;
  } finally { restarting = false; }
}

/** Another player started their village again: our copy of it becomes a new village too, and what we had agreed with the old one is over. */
function onRivalRestart(r: Rival, c: Cmd) {
  ui.toast(`${r.name} pulled their village down and started again.`, 'info');
  r.forked = false; r.liar = false;
  void loadReplica(r, [c]).then(() => { terrain.resetPads(); refreshAll(); forestDirtyFlag = true; rebuildForest(true); updatePeers(); });
  const tag = tagOf(r.key);
  for (const kind of [0, 1, 2]) if (lv.world.has_treaty(tag, kind)) { lv.world.treaty_end(tag, kind); commit({ op: 'treaty', idx: tag, kind, y: 0 }); }
  attackTargets.forEach((k, id) => { if (k === r.key) attackTargets.delete(id); });
  updateHud();
}

// ---------- testing tools ----------
/** Test tool: forget every saved village (all worlds) in this browser and start again from the empty map. Your identity and settings are kept. */
async function fullReset() {
  if (!(await ui.confirm('This deletes every saved village in this browser, in every world, and restarts from the empty map. Other players keep their own copies of your old village until they leave.', 'Delete everything', 'Reset the whole map?'))) return;
  resetting = true;
  try { for (const k of Object.keys(localStorage)) if (k.startsWith('flanders:save:')) localStorage.removeItem(k); } catch { /* blocked */ }
  for (const k of await saveStore.keys()) await saveStore.remove(k);
  await deleteCheckpoint(checkpointKey()); try { indexedDB.deleteDatabase('flanders'); } catch { /* blocked */ }
  location.reload();
}

/** Test hall (off the map's east coast): every building at every tier in rows, and the top tier with all its design options. Press again to go home. */
let showroom: THREE.Group | null = null;
function toggleShowroom() {
  const hide = (on: boolean) => { terrain.mesh.visible = on; deposits.group.visible = on; forest.group.visible = on && settings().trees; wildlife.group.visible = on && settings().crowds; atmo.invalidateShadows(); };   // the hall stands on its own platform: the land and its trees would clip through it
  if (showroom) { scene.remove(showroom); showroom = null; hide(true); ui.hallExit(false, toggleShowroom); rig.focus(lv.ox, lv.oz, 75); ui.toast('Back at your village.', 'info'); return; }
  const x0 = 960, z0 = -560, sr = buildShowroom(defs.map(d => ({ id: d.id, name: d.name, maxTier: d.maxTier })), tierName, x0, z0);
  showroom = sr.group; showroom.position.y = Math.max(1, terrain.heightAt(sr.spawn.x, sr.spawn.z)); scene.add(showroom); hide(false); rig.focus(sr.spawn.x, sr.spawn.z, 70);
  ui.hallExit(true, toggleShowroom);
  ui.toast('Test hall: one row per building, tiers left to right, then tier 2 and the top tier with every design option (the second-tier options and the village roof palettes have their own columns and row). Pan along the rows; press the button again to leave.', 'info');
}

async function runShowcaseVillage() {
  const [{ runModelVillageIn }, { buildShowcaseVillage }] = await Promise.all([import('./modelrunner'), import('./showcasevillage')]);
  if (!(await ui.confirm('This clears every building except the town hall and builds a showcase village: a square wall with round bastions, ramparts with crossbows and guns, and one of every building.', 'Build it', 'Build the showcase village?'))) return;
  const w = lv.world;
  const missing = runModelVillageIn({ world: w, commit: c => commit(c), changed: () => { deposits.sync(w.deposits_flat(), w.deposits_asleep()); deposits.refit(); forestDirtyFlag = true; afterLocalChange(); refreshTerrain(w); } }, buildShowcaseVillage);
  if (missing === false) { ui.toast('Not during a battle.', 'bad'); return; }
  lv.afterTick(); updateHud(); updateSelection();
  const f = w.buildings_flat(); rig.focus(f[2], f[3], 160);
  ui.toast(`The showcase village is ready: ${w.building_count()} buildings.${missing.length ? ` Not placed here: ${missing.join(', ')}.` : ' Every kind of building is in it.'}`, missing.length ? 'info' : 'good');
}

async function runModelVillage(ask: boolean) {
  if (ask && !(await ui.confirm('This clears every building except the town hall and builds a model village in its place.', 'Build it', 'Build the model village?'))) return;
  const { runModelVillageIn } = await import('./modelrunner');
  const w = lv.world;
  if (!runModelVillageIn({ world: w, commit: c => commit(c), changed: () => { deposits.sync(w.deposits_flat(), w.deposits_asleep()); deposits.refit(); forestDirtyFlag = true; afterLocalChange(); refreshTerrain(w); } })) { ui.toast('Not during a battle.', 'bad'); return; }
  lv.afterTick(); updateHud(); updateSelection();
  const f = w.buildings_flat(); rig.focus(f[2], f[3], 90);
  ui.toast(`Your model village is ready: ${w.building_count()} buildings.`, 'good');
}

function doCheat(action: number, a: number, b: number) {
  if (action === 103) { toggleShowroom(); return; }
  if (showroom) toggleShowroom();   // any other test action takes you back to your village first (the hall is only a drawing)
  if (action === 100) { runModelVillage(true); return; }
  if (action === 104) { void runShowcaseVillage(); return; }
  if (action === 101) { fullReset(); return; }
  if (action === 102) { const height = b > 0 ? b / 10 : 5; if (lv.world.flatten(a, height) === 0) { commit({ op: 'flatten', x: a, y: height * 10 }); afterLocalChange(); refreshTerrain(lv.world); ui.toast('The ground is levelled.', 'good'); } return; }
  if (action === 5) a = selectedIdx ?? -1;           // "burn selected building"
  if (action === 5 && a < 0) { ui.toast('Select a building first.', 'info'); return; }
  if (!lv.world.cheat(action, a, b)) return;
  commit({ op: 'cheat', kind: action, x: a, y: b });
  if (action === 8) { selectBuilding(null); afterLocalChange(); ui.toast('The terrain was reset.', 'good'); return; }
  if (action === 7) ui.toast('All fires are out.', 'good');
  lv.afterTick(); updateSelection(); updateHud();
}

// ---------- trade and treaties ----------
const doDecide = (option: number) => {
  const code = lv.world.choose(option);
  if (code === 0) { commit({ op: 'choose', kind: option }); sound.click(); afterLocalChange(); } else ui.toast(code === -6 ? 'You cannot afford that.' : code === -8 ? 'The woodpile is already full: there is nowhere to put more firewood.' : 'Cannot do that.', 'bad');
};

/** Another village is dealing with us: take the goods they sent, settle a caravan we sent, or answer a treaty (agreeing to a pact or peace costs us nothing). */
/** `res` is what applying `c` to our copy of their village returned (for an accept: [the coins they really paid]). For goods we take, returns the coins we paid. */
function onTrade(r: Rival, c: Cmd, res?: number[]): number | undefined {
  const w = lv.world, their = tagOf(r.key);
  if (c.op === 'goods') {   // their caravan reached us (we check on their copy of their village that it really did, so nobody can push goods on us)
    if (!r.village.world.is_awaiting(c.kind ?? 0, c.x ?? 0, myTag())) return;
    const kind = c.kind ?? 0, name = RES[kind & ~GIFT]?.name.toLowerCase() ?? 'goods';
    const paid = w.receive_goods_from(kind, c.x ?? 0, their);
    if (paid < 0) { commit({ op: 'turnback', kind: c.kind, x: c.x, to: r.key }); ui.toast(`${r.name}'s caravan was turned back: we want nothing from a hostile village.`, 'info'); return; }
    commit({ op: 'accept', kind: c.kind, x: c.x, idx: their, to: r.key, y: paid });   // (y is what we paid: the seller reads the same off its copy of our village)
    ui.toast(kind & GIFT ? `${r.name} sends us a gift: ${c.x} ${name}.` : `${r.name}'s caravan arrived: ${c.x} ${name}${paid ? `, we paid ${paid} gold` : ''}.`, 'good'); afterLocalChange();
    return paid;
  } else if (c.op === 'accept') {   // they took what our caravan carried
    const kind = c.kind ?? 0, gift = (kind & GIFT) !== 0, was = gift && w.is_awaiting(kind, c.x ?? 0, their), awaiting = w.is_awaiting(kind, c.x ?? 0, their);
    // what they paid, from our own copy of their village: their signed y is only a claim (audit A1.3)
    const paid = gift ? 0 : Math.max(0, res?.[0] ?? 0);
    if (!gift && c.y !== undefined && c.y !== paid) console.warn(`${r.name} says they paid ${c.y} gold for our caravan; their village shows ${paid}. ${paid} was used.`);
    const got = w.settle(kind, c.x ?? 0, their, paid);
    if (was) { commit({ op: 'settle', kind: c.kind, x: c.x, idx: their, y: 0 }); ui.toast(`${r.name} accepted your gift.`, 'good'); updateHud(); }
    else if (awaiting && !gift) { commit({ op: 'settle', kind: c.kind, x: c.x, idx: their, y: paid }); ui.toast(got > 0 ? `${r.name} paid ${got} gold for the goods.` : `${r.name} took the goods but had no gold to pay for them.`, got > 0 ? 'good' : 'bad'); updateHud(); }
  } else if (c.op === 'turnback') {   // they turned our caravan back: the goods come home
    if (w.caravan_returned(c.kind ?? 0, c.x ?? 0, their)) { commit({ op: 'carhome', kind: c.kind, x: c.x, idx: their }); ui.toast(`${r.name} turned your caravan back. The goods are home again.`, 'bad'); updateHud(); }
  } else if (c.op === 'treaty' && (c.y ?? 1) !== 0) {   // an offer: we agree, and tell them with our own signed copy (without `to`, so it is not answered again)
    const what = c.kind === 2 ? 'an alliance' : c.kind === 1 ? 'peace' : 'a trade pact';
    if (w.treaty_acceptable(their, c.kind ?? 0) && w.treaty_set(their, c.kind ?? 0, c.x ?? 10)) { commit({ op: 'treaty', idx: their, kind: c.kind, x: c.x }); ui.toast(`${r.name} offers ${what} for ${c.x} days. Agreed.`, 'good'); }
    else { commit({ op: 'treaty', idx: their, kind: c.kind, y: 0, to: r.key }); ui.toast(`${r.name} offers ${what}, but we do not trust them enough. Refused.`, 'info'); }
  } else if (c.op === 'treaty' && c.y === 0) {   // they turned our offer down: it is void on our side too
    w.treaty_end(their, c.kind ?? 0); commit({ op: 'treaty', idx: their, kind: c.kind, y: 0 }); ui.toast(`${r.name} refused your offer.`, 'info'); afterLocalChange();
  } else if (c.op === 'arrive') {   // their errand reached us: an offer is answered, a defiance or a war is taken into our village by our own command, the rest is only news
    const kind = c.kind ?? 0;
    if (kind <= 2) answerOffer(r, kind, c.x ?? 10);
    else if (isDiplomaticNews(kind)) return; // the sender's replay publishes durable news
    else if (kind === JK.RECLAIM) {   // their bailiff demands runaway villeins back: we decide in the Manor section
      if (!pendingReclaims.some(p => p.tag === their)) pendingReclaims.push({ from: r.key, tag: their, name: r.name, n: c.x ?? 0 });
      ui.toast(`${arrivedText(kind, r.name, 'you', false)} Answer in the Manor section of your town hall.`, 'info'); sound.alert();
    } else ui.toast(arrivedText(kind, r.name, 'you', false), 'good');
  } else if (c.op === 'manor') {   // runaway villeins (manor.rs): each side's record is set by its own command; we check theirs on our copy of their village
    const n = c.x ?? 0, mine = myTag();
    if (c.idx !== mine || n <= 0) return;
    if (c.kind === 1) {   // their runaways came to our chartered town: they settle as free folk
      if (r.village.world.manor_sent_to(mine) >= w.manor_harboured(their) + n && w.manor_harbour(their, n) === 0) { commit({ op: 'manor', kind: 2, idx: their, x: n }); afterLocalChange(); }
    } else if (c.kind === 3) {   // they gave ours back
      const got = w.manor_sent_to(their) - w.manor_fled_to(their);
      if (r.village.world.manor_gave_back(mine) >= got + n && w.manor_got_back(their, n) === 0) { commit({ op: 'manor', kind: 4, idx: their, x: n }); afterLocalChange(); }
    } else if (c.kind === 5) ui.toast(`${r.name} keeps your runaway villeins and sends your bailiff home empty-handed.`, 'bad');
  } else if (c.op === 'war') {
    ui.toast(`${r.name} has declared war on you!`, 'bad');
  }
}

/** How far the way to a village is: the length of the invisible path chained to its city (or the straight line while there is none). */
function roadTo(r: Rival): number {
  const p = lv.world.link_points(r.village.ox, r.village.oz); let d = 0;
  for (let k = 2; k < p.length; k += 2) d += Math.hypot(p[k] - p[k - 2], p[k + 1] - p[k - 1]);
  return Math.min(2900, d > 1 ? d : Math.hypot(r.village.ox - lv.ox, r.village.oz - lv.oz));
}
/** A neighbour answers an offer that has reached it: it agrees when it trusts us enough (and tells us with its own signed copy), otherwise the offer is void. */
function answerOffer(r: Rival, kind: number, days: number) {
  const w = lv.world, their = tagOf(r.key), what = kind === 2 ? 'an alliance' : kind === 1 ? 'peace' : 'a trade pact';
  if (w.treaty_acceptable_with(their, kind, r.village.world.honour()) && w.treaty_set(their, kind, days)) { commit({ op: 'treaty', idx: their, kind, x: days }); ui.toast(`${r.name} offers ${what} for ${days} days. Agreed.`, 'good'); }
  else { commit({ op: 'treaty', idx: their, kind, y: 0, to: r.key }); ui.toast(`${r.name} offers ${what}, but we do not trust them enough. Refused.`, 'info'); }
}

function realmOpen(chapter: RealmChapter): boolean {
  return realmAvailable(chapter, Number(lv.world.tick()), settings().allRealmFeatures);
}
function requireRealm(chapter: RealmChapter | undefined): boolean {
  if (!chapter || realmOpen(chapter)) return true;
  ui.toast(`${realmUnlockText(chapter)} Enable it now under Settings → Gameplay.`, 'info');
  return false;
}
function realmPreview(chapter: RealmChapter): string {
  return `<div class="act-sec" data-realm-chapter="${chapter}"><p class="muted">${realmUnlockText(chapter)} <button class="pbtn" data-act="realm-help">Help</button></p></div>`;
}

/** What the trade form in the peers pane asks for. Nothing happens at once: a caravan, an offer, an envoy, a wedding party or a herald sets out along the path to the other city and does its work on arrival. */
function doTrade(key: string, action: string, res: number, amount: number, escort: number): boolean {
  if (!requireRealm(realmActionChapter(action))) return false;
  const r = rivals.get(key); if (!r) { ui.toast('That village is not in this world.', 'bad'); return false; }
  const gift = action === 'gift'; if (gift) { action = 'caravan'; res += GIFT; }
  if (action === 'caravan' && !r.online && !r.ai) { ui.toast('That village is not online right now: caravans need somebody to take the goods.', 'bad'); return false; }
  const w = lv.world, their = tagOf(key), dist = roadTo(r);
  if (action === 'caravan') {
    const code = w.caravan_send(res, amount, their, dist, escort);
    if (code !== 0) { ui.toast(code === -2 ? 'You do not have that much to send.' : code === -3 ? 'Not enough spearmen for the escort.' : code === -4 ? 'The embassy has all its caravans out: upgrade it to send more at once.' : code === -5 ? 'They loathe you too much to take a gift.' : 'Cannot send that.', 'bad'); return false; }
    commit({ op: 'caravan', kind: res, x: amount, idx: their, y: dist, ax: escort }); sound.click(); ui.toast(`A ${gift ? 'gift caravan' : 'caravan'} of ${amount} ${RES[res & ~GIFT].name.toLowerCase()} sets out for ${r.name}.`, 'good'); updateHud(); return true;
  }
  const kind = action === 'alliance' ? JK.ALLIANCE : action === 'peace' ? JK.PEACE : action === 'envoy' ? JK.ENVOY : action === 'marriage' ? JK.MARRIAGE : action === 'war' ? JK.WAR : action === 'defy' ? JK_DEFY : JK.TRADE, days = kind <= 2 ? 30 : 0;
  const unlawful = kind === JK.WAR && !w.war_lawful_now(their);   // (judged again when the herald arrives: a defiance that comes in force before then still counts)
  const code = w.journey_start(kind, their, days, dist);
  if (code !== 0) {
    ui.toast(code === -7 && kind === JK_DEFY ? 'A herald with your defiance is already on his way.' : code === -8 ? 'The embassy has all its parties out: wait for one to arrive, or upgrade the embassy.' : code === -7 ? 'One of those is already on its way.' : code === -20 ? 'An envoy went recently: wait a few days.' : code === -21 ? 'They do not like you enough yet. Send envoys first.' : code === -6 ? (kind === JK.ENVOY ? 'An envoy costs 20 gold.' : 'A wedding costs 150 gold.') : code === -1 && kind === JK.MARRIAGE ? 'You are already married into that house.' : code === -22 ? (kind === 2 ? 'They will not ally with you yet: you need a trade pact and warm relations.' : kind === 0 ? 'They do not like you enough for a trade pact yet. Send an envoy.' : 'They will not make peace with you.') : 'Cannot send that now.', 'bad'); return false;
  }
  commit({ op: 'journey', kind, idx: their, x: days, y: dist }); sound.click(); updateHud();
  ui.toast(kind === JK.ENVOY ? `An envoy with gifts sets out for ${r.name}.` : kind === JK.MARRIAGE ? `A wedding party sets out for ${r.name}.` : kind === JK.WAR ? `A herald with your declaration of war rides for ${r.name}.${unlawful ? ` You have not defied them: unless a defiance is in force when he arrives, this is war without defiance (honour -${HONOUR_WAR_COST}).` : ''}` : kind === JK_DEFY ? `A herald rides to ${r.name} with your defiance. When he arrives your treaties and marriage with them end, and a war a day later is lawful.` : `Envoys set out for ${r.name} to offer ${kind === 2 ? 'an alliance' : kind === 1 ? 'peace' : 'a trade pact'} for ${days} days.`, kind === JK.WAR ? 'bad' : 'info');
  return true;
}

const isDiplomaticNews = (kind: number) => kind === JK.WAR || kind === JK_DEFY || kind === JK.MARRIAGE;

/** Caravans that arrived: tell the village they were sent to, so it can take them and pay. */
function pollTrade() {
  const d = lv.world.take_delivered();
  for (let i = 0; i + 2 < d.length; i += 3) { for (const [key, rv] of rivals) if (tagOf(key) === d[i + 2]) { if (rv.ai) aiTakesGoods(rv, d[i], d[i + 1]); else commit({ op: 'goods', kind: d[i], x: d[i + 1], to: key }); break; } }
  // errands of ours that reached their village: the core did the deed on this very tick; now the village hears of it and answers
  const a = lv.world.take_arrivals(), now = Number(lv.world.tick());
  for (let i = 0; i + 3 < a.length; i += 4) {
    const kind = a[i], tag = a[i + 1], days = a[i + 2];
    if (now - a[i + 3] > 40) continue;   // (an old arrival from a history that was just replayed)
    const r = [...rivals.values()].find(x => tagOf(x.key) === tag); if (!r) continue;
    const treachery = kind === JK.WAR && lv.world.war_lawful(tag) === 0;
    ui.toast(kind === JK_DEFY ? `Your herald reached ${r.name} with your defiance: your treaties and marriage with them are ended.` : arrivedText(kind, 'you', r.name, true) + (treachery ? ` It was war without defiance: your honour falls to ${lv.world.honour()}.` : ''), kind === JK.WAR || kind === JK_DEFY ? 'bad' : 'good'); updateHud();
    if (treachery) for (const o of rivals.values()) if (o.ai && o !== r) o.village.world.hear(HEAR_TREACHERY, myTag(), false);   // the computer's villages hear of it and hold it against us (players see it in our honour)
    if (isDiplomaticNews(kind)) continue;
    if (r.ai) aiAnswers(r, kind, days);
    else if (r.online) commit({ op: 'arrive', kind, x: days, to: r.key });
    else if (kind <= 2 && !r.village.world.treaty_acceptable(myTag(), kind)) { lv.world.treaty_end(tag, kind); commit({ op: 'treaty', idx: tag, kind, y: 0 }); ui.toast(`${r.name} turned the offer down.`, 'info'); }
  }
}

/** An army that has stopped beside an abbey, a ruin or a bandit camp goes in. */
function visitPlace(id: number) {
  const code = lv.world.visit_neutral(id);
  if (code === -2) { ui.toast('There is no place here to enter. March the army right up to an abbey, a ruin, a camp or a lair.', 'info'); return; }
  if (code === -3) { ui.toast('This place has already been used.', 'info'); return; }
  if (code === -5) { ui.toast(`An army needs at least 3 foot soldiers to leave a garrison at a mineshaft.`, 'info'); return; }
  if (code === -7) { ui.toast('Outlaws have sacked this abbey: the monks have nothing to give for now.', 'info'); return; }
  if (code === -4) { ui.toast('A fight is already on: finish it first.', 'info'); return; }
  if (code < 0) return;
  pendingArmyOrders.delete(id);
  commit({ op: 'visit', idx: id }); afterLocalChange(); updateDets();
  if (code === 3 || code === 4) return;   // a lair or the plague doctor's camp: the fight is on and the banner tells the story (the report says how it ended)
  if (code === 5) { ui.toast('The mineshaft is yours: a garrison stays to hold it and ore comes home every day.', 'good'); if (selectedPlace) updateSelection(); return; }
  ui.toast(code === 0 ? 'The monks heal your sick.' : code === 1 ? 'The ruin gives up its hoard.' : code === 2 ? 'The bandit camp is cleared and its coin is yours (stronger camps and bigger villages pay more).' : 'The camp was too strong: half your army fell. Try again with more men.', code >= 100 ? 'bad' : 'good');
}

// ---------- wild places: hover, select, send an army in ----------
const PLACE_NAMES = ['Abbey', 'Ruined castle', 'Bandit camp', 'Lair', "Plague Doctor's camp", 'Abandoned mineshaft', 'Manor site'];
const PLACE_TEXT = [
  'Monks who tend the sick. An army that enters ends any plague in your village and lifts spirits for fifteen days.',
  'An abandoned castle with a hoard of stone, iron, gold and planks in its cellars. An army that enters carries it home.',
  'Outlaws behind a stockade. A strong enough army clears it and takes its coin and iron; a weak one loses half its men. Clearing every camp and lair breaks the raiders.',
  'A warlord holds out among the boulders. Entering starts a real battle against the boss and his band.',
  'The Plague Doctor spreads sickness from here. Entering starts a battle: kill the doctor to end it.',
  'An old mine in the hills. An army that enters claims it and leaves up to eight foot soldiers as a garrison; while they hold it, ore comes home every day. Outlaws from camps nearby attack it now and then: a bigger garrison is attacked less often.',
  'A manor held from a lord. A Manor House provides grain. A Tower House watches the surrounding camps.',
];
/** Armies whose march ends at a wild place, to go in when they get there. */
const visitOnArrival = new Map<number, { x: number; z: number }>();
let selectedPlace: { x: number; z: number } | null = null;
/** A wild place as the core tells it (`neutral_info`): a, b, c depend on the kind (abbey: goodwill, days to the next healing, days sacked; camp: returns, days before outlaws may return, watched; shaft: garrison, ore a day, ore). */
type PlaceInfo = { kind: number; x: number; z: number; done: boolean; need: number; gold: number; iron: number; h: number; index: number; a: number; b: number; c: number; road: boolean; pile: number; cart: number; cartDays: number };
function placeInfo(x: number, z: number, r = 3): PlaceInfo | null {
  const v = lv.world.neutral_info(x, z, r); if (!v.length) return null;
  return { kind: v[0], x: v[1], z: v[2], done: v[3] > 0, need: v[4], gold: v[5], iron: v[6], h: v[7], index: v[8], a: v[9], b: v[10], c: v[11], road: v[12] > 0, pile: v[13], cart: v[14], cartDays: v[15] };
}
/** The wild place on the ground under the pointer, if one has been found. */
function placeUnder(r: THREE.Raycaster): PlaceInfo | null {
  const hit = terrain.pick(r.ray); if (!hit) return null;
  const p = camps.placeAt(hit.x, hit.z); return p ? placeInfo(p.x, p.z) : null;
}
const strengthWord = (h: number) => h < 0.25 ? 'weak' : h < 0.55 ? 'well armed' : h < 0.8 ? 'strong' : 'fearsome';
function placeStatus(p: PlaceInfo) {
  if (p.kind === 6) return p.a === 2 ? 'Tower House' : p.a === 3 ? "Knight's fee" : 'Manor House';
  if (p.kind === 5) return p.done ? `Yours: ${p.a} soldiers hold it` : 'Abandoned';
  if (p.kind === 0 && p.c > 0) return `Sacked by outlaws (${p.c} days)`;
  if (!p.done) return p.kind === 0 ? 'The monks will help an army that comes to them' : p.kind === 1 ? 'Its hoard is still there' : 'Still held';
  return p.kind === 0 ? 'Visited: the monks have helped you' : p.kind === 1 ? 'Looted' : 'Cleared';
}
function placeTip(p: PlaceInfo) {
  const what = p.kind === 2 && !p.done ? `${strengthWord(p.h)}${p.a > 0 ? `, back for the ${['', 'second', 'third', 'fourth', 'fifth', 'sixth'][p.a] ?? 'n-th'} time` : ''} · ` : '';
  return `<b>${PLACE_NAMES[p.kind]}</b><small>${what}${placeStatus(p)} · click for details${multiDets.length && !p.done ? ' · right-click to send the selected armies in' : ''}</small>`;
}
function selectPlace(p: { x: number; z: number } | null) {
  selectedPlace = p;
  if (p) { setMulti([]); selectedIdx = null; selectedRuin = null; selectKind(null); ui.showSelectedTab(); }
  updateSelection();
}
/** The armies in the field, nearest the place first: id, distance and strength. */
function armiesFor(p: PlaceInfo) {
  const f = lv.world.det_flat(), out: { id: number; dist: number; power: number; state: number }[] = [];
  for (let o = 0; o < f.length; o += 17) out.push({ id: f[o], dist: Math.hypot(f[o + 1] - p.x, f[o + 2] - p.z), power: lv.world.det_power(f[o]), state: f[o + 8] });
  return out.sort((a, b) => a.dist - b.dist);
}
function placePane(p: PlaceInfo) {
  const armies = armiesFor(p).slice(0, 5);
  let html = `<div><div class="eyebrow">Wild place${p.done ? ' · ' + placeStatus(p) : ''}</div><h2>${PLACE_NAMES[p.kind]}</h2><p class="muted">${p.done ? placeStatus(p) : p.kind === 2 ? `A ${strengthWord(p.h)} band` : placeStatus(p)}</p></div><p>${PLACE_TEXT[p.kind]}</p>`;
  if ((p.kind === 2 && p.done) || p.kind === 6) {
    const holding = records(lv.world.fiefs_flat(), 3).find(([site]) => site === p.index);
    if (!realmOpen('fiefs') && !holding) html += realmPreview('fiefs');
    else if (!holding) html += `<div class="btnrow wrap">
      <button class="pbtn" data-act="fief:1:${p.index}">Build Manor House (100 gold, 60 stone)</button>
      <button class="pbtn" data-act="fief:2:${p.index}">Build Tower House (150 gold, 60 stone)</button></div>`;
    else html += holding[1] === 1 && !holding[2]
      ? `<p>Manor House · grain from tenant holdings.</p>${realmOpen('fiefs') ? `<button class="pbtn" data-act="fief:3:${p.index}">Enfeoff a knight</button>` : realmPreview('fiefs')}`
      : `<p>${holding[2] ? 'Granted to a vassal' : holding[1] === 2 ? 'Tower House · watches the nearby camps' : "Knight's fee"}</p>`;
  }
  if (!p.done && p.kind === 2) html += `<div><h3>Strength</h3><p>An army needs a strength of <b>${Math.round(p.need / 100)}</b> to clear it.</p></div><div><h3>Reward</h3><p>${resIcon(GOLD)} ${p.gold} gold, ${resIcon(IRON)} ${p.iron} iron</p></div>`;
  if (!p.done && p.kind === 1) html += `<div><h3>Hoard</h3><p>Stone, iron, planks and about ${resIcon(GOLD)} ${p.gold} gold.</p></div>`;
  if (p.kind === 2 && p.a > 0 && !p.done) html += `<p class="muted">Outlaws have come back here ${p.a} time${p.a > 1 ? 's' : ''}: it is stronger and pays more each time.</p>`;
  if (p.kind === 2 && p.done) html += `<div><h3>Will they come back?</h3><p>${p.c ? 'No: it is watched (an army, a watchtower, a toll post or a garrisoned mineshaft is near).' : p.b > 0 ? `It stands empty. In ${p.b} day${p.b === 1 ? '' : 's'} outlaws may move back in, unless an army, a watchtower or toll post within reach, or a mineshaft garrison nearby keeps watch.` : 'Outlaws may move back in any day now, unless something keeps watch over it.'}</p></div>`;
  if (p.kind === 0 && p.done) {   // the monks as neighbours: tithes, healing once a season, herbs
    const cost = lv.world.tithe_cost(), gold = lv.world.stocks()[GOLD];
    html += `<div><h3>The monks</h3><p>Goodwill <b>${p.a}</b> / 100${p.a >= 40 ? ' · their herbs heal one sick villager a day' : ' · at 40 they send herbs that heal one sick villager a day'}.</p>`
      + `<p>${p.c > 0 ? `Sacked: they can take no tithe for ${p.c} day${p.c === 1 ? '' : 's'}.` : p.b > 0 ? `A tithe now raises goodwill; it heals all your sick again in ${p.b} day${p.b === 1 ? '' : 's'}.` : 'A tithe now raises goodwill and heals all your sick at once.'}</p>`
      + `<button class="pbtn primary" data-act="place:tithe:${p.index}" ${p.c > 0 || gold < cost ? 'disabled' : ''}>Pay a tithe (${resIcon(GOLD)} ${cost})</button></div>`;
    html += `<p class="muted">Outlaws from a camp nearby may sack an abbey nobody watches. An army standing here, or clearing the camps around it, protects it.</p>`;
  }
  if (p.kind === 5) {
    const ore = p.c === 5 ? 'iron ore' : 'gold ore';
    html += `<div><h3>Ore</h3><p>${resIcon(p.c)} ${p.b} ${ore} a day is dug while it is held.</p>`;
    if (p.road) html += `<p>A road joins it to your castle: everything dug comes home every day.</p>`;
    else {
      html += `<p>No road: a slow mule train carries ${p.b * 2} at a time${p.cart > 0 ? ` (now ${p.cart} on the way, home in ${p.cartDays} day${p.cartDays === 1 ? '' : 's'})` : ''}. Most of what is dug waits at the mouth${p.pile > 0 ? ` (${p.pile} now)` : ''}.</p>`;
      if (p.done) { const plan = lv.world.shaft_road_plan(p.index), cost = plan.length / 2, wood = lv.world.stocks()[0];
        html += plan.length ? `<button class="pbtn primary" data-act="place:road:${p.index}" ${wood < cost ? 'disabled' : ''}>Lay a road to it (${cost} wood)</button>` : '<p class="muted">There is no dry way to lay a road from your castle to it.</p>'; }
    }
    html += `</div>`;
    if (p.done) html += `<p class="muted">The garrison eats from your stores like every soldier; if the food runs out, one of them deserts each day.</p>`;
    html += p.h > 0 ? `<p class="muted">Outlaws camp within reach: about a ${Math.max(1, Math.round(p.h))}% chance a day of an attack on a small garrison (less with more men). Each attack kills half the garrison. Clearing the camp nearby ends it.</p>` : '<p class="muted">No outlaw camp is within reach: it is safe for now.</p>';
    if (p.done) html += `<button class="pbtn" data-act="place:abandon:${p.index}">Abandon (the garrison comes home)</button>`;
  }
  if (!p.done) {
    if (!armies.length) html += `<p class="muted">You have no army in the field. Form one at the barracks (Military tab), then send it here.</p>`;
    else {
      html += `<div><h3>Your armies</h3>`;
      for (const a of armies) {
        const near = a.dist < 14, odds = p.kind === 2 ? (a.power >= p.need ? '<span class="good">strong enough</span>' : '<span class="bad">too weak</span>') : '';
        html += `<div class="btnrow wrap"><span>Army ${a.id} · strength ${Math.round(a.power / 100)}${odds ? ' · ' + odds : ''}${near ? ' · here' : ` · ${Math.round(a.dist)} away`}</span>`
          + (near ? `<button class="pbtn primary" data-act="place:enter:${a.id}">Enter</button>` : `<button class="pbtn" data-act="place:send:${a.id}">${visitOnArrival.has(a.id) ? 'On its way' : 'Send in'}</button>`) + `</div>`;
      }
      html += `</div>`;
    }
  }
  return html;
}
function placeAct(a: string) {
  const p = selectedPlace && placeInfo(selectedPlace.x, selectedPlace.z); if (!p) return;
  const [, what, idText] = a.split(':'), id = Number(idText);
  if (what === 'enter') { visitOnArrival.delete(id); visitPlace(id); updateSelection(); }
  else if (what === 'road') {   // the road the core plans, laid as `road` commands of up to 60 points, each starting where the last ended
    const plan = lv.world.shaft_road_plan(id); if (!plan.length) { ui.toast('There is no dry way to lay a road there.', 'bad'); return; }
    let code = 0;
    for (let i = 0; code === 0 && i + 1 < plan.length / 2; ) {   // pieces of up to 60 points (the core's `lay_road` takes 64), each starting on the last point of the one before
      const end = Math.min(i + 59, plan.length / 2 - 1), piece = Array.from(plan.slice(i * 2, (end + 1) * 2));
      code = lv.world.lay_road(Int32Array.from(piece)); commit({ op: 'road', units: piece });   // (sent even when it stopped part way: what was laid is laid on every copy)
      i = end;
    }
    afterLocalChange(); updateHud();
    ui.toast(code === 0 ? 'The road to the mineshaft is laid: its ore now comes home every day.' : `The road could not be laid all the way (${PLACE_ERRORS[code] ?? 'something is in the way'}). Finish it with the road tool.`, code === 0 ? 'good' : 'bad');
    updateSelection();
  }
  else if (what === 'tithe' || what === 'abandon') {
    const action = what === 'tithe' ? 1 : 2, code = lv.world.wild_act(action, id);
    if (code >= 0) { commit({ op: 'wild', kind: action, idx: id }); afterLocalChange(); updateHud(); ui.toast(action === 2 ? 'The garrison leaves the mineshaft and marches home to the barracks.' : code === 0 ? 'The monks take your tithe and heal your sick.' : 'The monks take your tithe and pray for your village.', 'good'); }
    else ui.toast(code === -6 ? 'Not enough gold for the tithe.' : code === -7 ? 'The abbey has been sacked: the monks take no tithe for now.' : code === -3 ? (action === 1 ? 'Send an army to meet the monks first.' : 'That mineshaft is not yours.') : 'That cannot be done.', 'bad');
    updateSelection();
  }
  else if (what === 'send') void sendToPlace([id], p);
}
/** March armies to the edge of a wild place; each goes in when it gets there. */
async function sendToPlace(ids: number[], p: PlaceInfo) {
  if (p.done) { ui.toast(p.kind === 5 ? 'You already hold this mineshaft.' : `This ${PLACE_NAMES[p.kind].toLowerCase()} has already been ${placeStatus(p).toLowerCase()}.`, 'info'); return; }
  const f = lv.world.det_flat(), pos = new Map<number, [number, number]>(); for (let o = 0; o < f.length; o += 17) pos.set(f[o], [f[o + 1], f[o + 2]]);
  const sent = await orderArmies(ids, async (id, k) => {
    const at = pos.get(id); if (!at) return false;
    const d = Math.hypot(at[0] - p.x, at[1] - p.z), r = 11 + k * 0.6;
    if (d < 14) { visitPlace(id); return true; }
    const a = Math.atan2(at[1] - p.z, at[0] - p.x) + k * 0.25;
    const ok = await orderMarch(id, p.x + Math.cos(a) * r, p.z + Math.sin(a) * r);
    if (ok) visitOnArrival.set(id, { x: p.x, z: p.z });
    return ok;
  });
  if (sent) ui.toast(`${sent > 1 ? `${sent} armies march` : 'The army marches'} on the ${PLACE_NAMES[p.kind].toLowerCase()} and will go in when it arrives.`, 'info');
  updateSelection();
}
/** What the place models show that the list of places does not: abbeys that lie sacked, and the camp a raid sets out from (a beacon of smoke). */
function syncWildState(w: World) {
  const n = w.neutrals_flat();
  for (let i = 0; i + 3 < n.length; i += 4) if (n[i] === 0) { const p = placeInfo(n[i + 1], n[i + 2], 1); if (p) camps.setSacked(p.x, p.z, p.c > 0); }
  const src = w.raid_source(); camps.setAlarm(src.length ? { x: src[0], z: src[1] } : null);
}
/** Armies sent to a wild place go in once they have stopped beside it; one stopped elsewhere forgets the errand. */
function checkVisits() {
  if (!visitOnArrival.size) return;
  const f = lv.world.det_flat(), at = new Map<number, number>(); for (let o = 0; o < f.length; o += 17) at.set(f[o], o);
  for (const [id, p] of visitOnArrival) {
    const o = at.get(id); if (o === undefined) { visitOnArrival.delete(id); continue; }
    if (pendingArmyOrders.has(id)) continue;
    const st = f[o + 8]; if (st !== 0 && st !== 5) continue;   // still on the way
    visitOnArrival.delete(id);
    if (Math.hypot(f[o + 1] - p.x, f[o + 2] - p.z) < 14) { if (st === 5) { lv.world.det_halt(id); commit({ op: 'halt', idx: id }); } visitPlace(id); if (selectedPlace) updateSelection(); }
  }
}

// ---------- war between players ----------
function doTrain(kind: number, n: number) {
  const res = lv.world.train(kind, n);
  if (res !== 0) { ui.toast(PLACE_ERRORS[res] ?? 'Cannot train that', 'bad'); return; }
  commit({ op: 'train', kind, x: n }); sound.train(); ui.toast(`${n} × ${units[kind].name} queued at the barracks.`, 'good'); lv.afterTick(); updateHud();
}

function doUntrain(kind: number, n: number) {
  if (replay?.target === lv) return;
  const n2 = Math.min(n, lv.world.queued()[kind] ?? 0);
  if (n2 <= 0 || lv.world.train_cancel(kind, n2) !== 0) { ui.toast('Nothing of that kind is queued.', 'bad'); return; }
  commit({ op: 'untrain', kind, x: n2 }); ui.toast(`${n2} × ${units[kind].name} taken out of the queue and refunded.`, 'info'); lv.afterTick(); updateHud();
}

function doResearch(id: number) {
  if (replay?.target === lv) return;
  const code = lv.world.military_research(id);
  if (code !== 0) { ui.toast(code === -35 ? 'This study needs a Library, or a better one.' : code === -3 ? 'Make the study it builds on first.' : code === -6 ? 'Insufficient supplies.' : 'This is already studied.', 'bad'); return; }
  void commit({ op: 'research', kind: id });
  ui.toast('Study complete.', 'good'); updateHud(); updateSelection();
}

/** Send a field army against a rival village: it halts just outside their border (on our side) and attacks once it gets there. */
async function marchOn(id: number, key: string, r: Rival): Promise<boolean> {
  const dx = lv.ox - r.village.ox, dz = lv.oz - r.village.oz, dl = Math.hypot(dx, dz) || 1, stand = r.village.radius + 12;
  const tx = r.village.ox + dx / dl * stand, tz = r.village.oz + dz / dl * stand;
  const ax = r.village.ox, az = r.village.oz;
  const res = await plannedArmyOrder(id, tx, tz, 2, ax, az, () => rivals.get(key) === r && !lv.world.battle_active());
  if (res === null) return false;
  if (res !== 0) { ui.toast(MARCH_ERRORS[res] ?? 'No route there.', 'bad'); return false; }
  attackTargets.set(id, key); commit({ op: 'march', idx: id, x: tx, y: tz, to: key, ax, ay: az });
  return true;
}

async function doAttack(key: string, u: number[]) {
  const r = rivals.get(key); if (!r) { ui.toast('That village is not in this world.', 'bad'); return; }
  if (!atWarWith(key)) { ui.toast(NOT_AT_WAR(r.name), 'bad'); return; }
  if (lv.world.battle_active()) { ui.toast('You cannot march while your own village is under attack.', 'bad'); return; }
  const id = lv.world.det_form(Uint32Array.from(u));
  if (!id) { ui.toast('You do not have that many soldiers in the barracks. To send an army you already have in the field, select it on the map first.', 'bad'); return; }
  commit({ op: 'form', units: u }); lv.afterTick(); selectDet(id); updateHud();
  if (await orderArmies([id], () => marchOn(id, key, r))) ui.toast(`Your army sets out for ${r.name}. It attacks when it arrives.`, 'good');
}

/** The armies you have selected march to an ally's village to help: when they arrive the ally is asked to let them in. */
async function doAssistSelected(key: string) {
  const r = rivals.get(key); if (!r) { ui.toast('That village is not in this world.', 'bad'); return; }
  if (!isAlly(key)) { ui.toast(`You are not allied with ${r.name}.`, 'bad'); return; }
  if (!r.online && !r.ai) { ui.toast(`${r.name} is away and cannot take troops in.`, 'info'); return; }
  if (lv.world.battle_active()) { ui.toast('You cannot march while your own village is under attack.', 'bad'); return; }
  const ids = multiDets.length ? multiDets : selectedDet !== null ? [selectedDet] : [];
  if (!ids.length) { ui.toast('Select an army first.', 'info'); return; }
  const sent = await orderArmies(ids, id => marchOn(id, key, r));
  if (sent) ui.toast(sent > 1 ? `${sent} armies set out to help ${r.name}.` : `Your army sets out to help ${r.name}. ${r.name} is asked to let it in when it arrives.`, 'good');
}

/** An ally's soldiers have reached our village: let them in (they fight beside our defenders until they are sent home) or send them back. */
/** `sent`: what their sendaid really took out of the field on our copy of their village; the units in the command are only a claim (as for an attack, audit A1.2). */
async function receiveAid(from: Rival, c: Cmd, sent: number[] | undefined) {
  const soldiers = attackUnits(sent); if (!soldiers) return;
  const tag = tagOf(from.key), n = soldiers.reduce((a, b) => a + b, 0);
  const refuse = () => { void commit({ op: 'refuse', to: from.key, units: soldiers }); };
  if (!isAlly(from.key) || watch.away || replay?.target === lv) { refuse(); return; }
  const names = soldiers.map((k, i) => k > 0 ? `${k} ${(units[i]?.name ?? 'soldiers').toLowerCase()}` : '').filter(Boolean).join(', ');
  const yes = await Promise.race([ui.confirm(`${from.name} sends ${n} soldiers (${names}) to stand with your defenders. They eat from your stores and fight beside your soldiers whenever you are attacked, until you send them home.`, 'Let them in', `${from.name} offers help`, 'Send them back'), new Promise<boolean>(res => setTimeout(() => res(false), 90_000))]);
  if (yes && lv.world.host_guests(tag, Uint32Array.from(soldiers))) {
    void commit({ op: 'host', from: from.key, tag, units: soldiers });
    sendFeudal(from, 15, 0);
    ui.toast(`${from.name}'s soldiers are in your village. They fight beside your defenders.`, 'good'); lv.afterTick(); updateHud(); return;
  }
  if (yes) ui.toast(`${from.name}'s soldiers cannot be taken in just now (too many guests, or the alliance has ended).`, 'info');
  refuse();
}

/** Send an ally's soldiers who are guests here home (`asked`: they asked to go). Those still in a fight stay until it is over. */
function sendGuestsHome(r: Rival, asked: boolean) {
  const tag = tagOf(r.key), back = Array.from(lv.world.release_guests(tag));
  if (back.some(n => n > 0)) {
    if (r.ai) r.village.world.return_refused_army_from(myTag(), Uint32Array.from(back));
    void commit({ op: 'unhost', to: r.key, tag, units: back }); ui.toast(`${r.name}'s soldiers are on their way home.`, 'info'); lv.afterTick(); updateHud(); }
  else if (!asked || lv.world.battle_active()) ui.toast(lv.world.battle_active() ? `${r.name}'s soldiers are fighting: they can leave when it is over.` : `${r.name} has no soldiers in your village.`, 'info');
}

/** Ask an ally for help: a message, nothing more (they decide what to send). */
function askForHelp(key: string) {
  const r = rivals.get(key); if (!r || !isAlly(key)) { ui.toast('Only an ally can be asked for help.', 'info'); return; }
  void commit({ op: 'ask', to: key, kind: 1 }); ui.toast(`You ask ${r.name} for help.`, 'good');
}

/** Ask an ally to send our soldiers, who are guests in their village, home. */
function recallAid(key: string) {
  const r = rivals.get(key); if (!r) return;
  void commit({ op: 'recallaid', to: key }); ui.toast(`You ask ${r.name} to send your soldiers home.`, 'info');
}

/** The armies you have selected march on the village. */
async function doAttackSelected(key: string) {
  const r = rivals.get(key); if (!r) { ui.toast('That village is not in this world.', 'bad'); return; }
  if (!atWarWith(key)) { ui.toast(NOT_AT_WAR(r.name), 'bad'); return; }
  if (lv.world.battle_active()) { ui.toast('You cannot march while your own village is under attack.', 'bad'); return; }
  const ids = multiDets.length ? multiDets : selectedDet !== null ? [selectedDet] : [];
  if (!ids.length) { ui.toast('Select an army first.', 'info'); return; }
  const sent = await orderArmies(ids, id => marchOn(id, key, r));
  if (sent) ui.toast(sent > 1 ? `${sent} armies set out for ${r.name}. They attack when they arrive.` : `Your army sets out for ${r.name}. It attacks when it arrives.`, 'good');
}

// ---------- field armies: muster, select, order ----------
const MARCH_ERRORS: Record<number, string> = { [-1]: 'That army no longer exists.', [-2]: 'There is no way through to there.', [-3]: 'Catapults need spearmen or swordsmen with them to cut a way through the forest.', [-5]: 'That water is too wide to cross.' };

function doMuster(u: number[], selectAllArmies = false) {
  const id = lv.world.det_form(Uint32Array.from(u));
  if (!id) { ui.toast('You do not have that many soldiers in the barracks.', 'bad'); return; }
  commit({ op: 'form', units: u }); lv.afterTick(); if (selectAllArmies) selectDets(lv.field.ids()); else selectDet(id); updateHud(); ui.toast(selectAllArmies ? 'Field army mustered. All field armies are selected.' : 'Field army mustered. Right-click the ground to send it somewhere.', 'good');
}

let multiDets: number[] = [];   // every selected army; selectedDet is the first
function selectDet(id: number | null) { selectDets(id === null ? [] : [id]); }
function selectDets(ids: number[]) {
  cancelMarchPreview();
  if (ids.length) { const guests = guestIds(); if (ids.some(id => guests.has(id))) { ids = ids.filter(id => !guests.has(id)); if (!ids.length) ui.toast('Soldiers sent by an ally are not yours to command: they fight beside your defenders by themselves. Send them home from the village list.', 'info'); } }
  multiDets = ids; selectedDet = ids[0] ?? null; lv.field.select(ids); ui.setSelectedArmies(ids.length);
  if (ids.length) { selectKind(null); selectBuilding(null); selectRuin(null); ui.setTab('army'); if (touchInput) ui.hint(`${ids.length > 1 ? ids.length + ' armies' : 'Army ' + ids[0]} selected · hold the ground to march there · turn on Select more, then tap armies to add or remove them · double-tap an army to take every army in view`); else ui.hint(`${ids.length > 1 ? ids.length + ' armies' : 'Army ' + ids[0]} selected · right-click the ground to march${ids.length > 1 ? ' · Ctrl+right-click keeps army spacing' : ''} · Shift+click adds or removes one · drag a box to select several · ${keyNames('haltArmy')} halt · ${keyNames('recallArmy')} send home · ${keyNames('cancel')} deselect`); }
  else if (selectedKind === null) ui.hint(null);
  showRoute(); updateDets();
}

/** Armies whose banner is inside the dragged rectangle (screen pixels). */
function boxSelect(x0: number, y0: number, x1: number, y1: number, add = false) {
  const a = Math.min(x0, x1), b = Math.max(x0, x1), c = Math.min(y0, y1), d = Math.max(y0, y1), v = new THREE.Vector3();
  const ids = lv.field.ids().filter(id => { const p = lv.field.position(id)!; v.set(p.x, terrain.heightAt(p.x, p.z) + 2, p.z).project(rig.cam); const sx = (v.x * 0.5 + 0.5) * viewW(), sy = (-v.y * 0.5 + 0.5) * viewH(); return v.z < 1 && sx >= a && sx <= b && sy >= c && sy <= d; });
  if (ids.length) { const all = add ? [...new Set([...multiDets, ...ids])] : ids; selectDets(all); ui.toast(all.length > 1 ? `${all.length} armies selected — right-click to march them all.` : 'Army selected.', 'info'); }
  else if (!add && multiDets.length) selectDets([]);   // a box round nothing lets go of the selection
}

/** Armies shown on the screen, with where. */
function armiesOnScreen() {
  const v = new THREE.Vector3(), out: { id: number; sx: number; sy: number }[] = [];
  for (const id of lv.field.ids()) { const p = lv.field.position(id); if (!p) continue; v.set(p.x, terrain.heightAt(p.x, p.z) + 1.5, p.z).project(rig.cam); if (v.z < 1) out.push({ id, sx: (v.x * 0.5 + 0.5) * viewW(), sy: (-v.y * 0.5 + 0.5) * viewH() }); }
  return out;
}
/** Troops and the banner select their army. A small screen-space margin also helps with distant banners. */
function pickArmy(e: { clientX: number; clientY: number }, r = pointerRay(e), ground?: THREE.Vector3 | null): number | null {
  const picker = new ArmyPicker(r.ray);
  const troops = settings().crowds && crowd.group.visible && !showroom;
  lv.field.pick(picker, troops);
  if (troops) lv.army.pick(picker);
  pickedPart = '';
  if (picker.hit) {
    const land = ground === undefined ? terrain.pick(r.ray) : ground;
    if (!land || r.ray.origin.distanceTo(land) + 0.2 >= picker.hit.distance) { pickedPart = picker.hit.part; return picker.hit.id; }
    return null;
  }
  return nearestWithin(armiesOnScreen(), e.clientX, e.clientY, 34)?.id ?? null;
}
let lastArmyClick = { t: 0, id: -1 };
let pickedPart = '';   // what pickArmy last hit of the army: 'tent' and 'trough' are the camp itself

const CAMP_UNITS = ['spearmen', 'archers', 'swordsmen', 'knights', 'catapults', 'rams'];
/** "8 spearmen, 4 archers": what is in an army (the siege engines are left out when `soldiersOnly`). */
function unitsText(units: number[], soldiersOnly = false) { return units.map((n, k) => n > 0 && (!soldiersOnly || k < 4) ? `${n} ${CAMP_UNITS[k]}` : '').filter(Boolean).join(', '); }
/** What a camp tells the player: how many troops are in it (of the whole army if some are still on the road), what kinds, and the engines beside it; null if the army has no camp up. */
function campText(id: number): string | null {
  const c = lv.field.campTroops(id), u = detUnits(id);
  if (!c || !u) return null;
  const kinds = unitsText(u, true), engines = unitsText(u.map((n, k) => k >= 4 ? n : 0));
  const head = c.here >= c.of ? `${c.of} troops in camp` : `${c.here} of ${c.of} troops in camp (the rest are on the way)`;
  return `${head}${kinds ? ` · ${kinds}` : ''}${engines ? ` · ${engines} parked outside` : ''}`;
}

/** Draw the selected army's remaining route. */
function showRoute() {
  if (selectedDet === null) { pathLine?.set(null); return; }
  const p = lv.world.det_path(selectedDet);
  pathLine?.set(p.length >= 6 ? Array.from(p) : null);
}

interface MarchPreview { id: number; world: World; revision: bigint; battleTick: bigint | null; request: MarchPreviewRequest }
interface ArmyRouteJob {
  world: World;
  request: Omit<ArmyRouteRequest, 'snapshot'>;
  current(): boolean;
  done(routes: Uint8Array | null): void;
}
let marchPreviewWorker: Worker | null = null;
let marchPreviewUnavailable = false;
let previewInFlight: MarchPreview | null = null, previewWanted: MarchPreview | null = null;
let previewWorld: World | null = null, previewRevision: bigint | null = null;
let previewBattleTick: bigint | null = null, previewShown: MarchPreview | null = null;
let armyRouteInFlight: ArmyRouteJob | null = null;
const armyRouteQueue: ArmyRouteJob[] = [];
const pendingArmyOrders = new Map<number, symbol>();
/** Armies marching to join another (a merge ordered from too far off): army → the army it joins once it is there. */
const joinUps = new Map<number, number>();
const joinTries = new Map<number, number>();
/** The orders above that the core does not keep, for the save (audit 2026-12-09 B2; see armyorders.ts). */
function armyOrders(): ArmyOrders {
  return {
    visit: [...visitOnArrival].map(([id, p]) => [id, p.x, p.z]),
    join: [...joinUps].map(([id, to]) => [id, to, joinTries.get(id) ?? 0]),
    crown: [...crownMarch],
  };
}
/** After loading: march targets from the history, the rest from the save, for the armies still in the field. */
function restoreArmyOrders(targets: Map<number, string>, stored: ArmyOrders) {
  const f = lv.world.det_flat(), alive = new Set<number>();
  for (let o = 0; o < f.length; o += 17) alive.add(f[o]);
  const o = keepLiving(stored, alive);
  for (const [id, key] of targets) if (alive.has(id)) attackTargets.set(id, key);
  for (const [id, x, z] of o.visit) visitOnArrival.set(id, { x, z });
  for (const [id, to, tries] of o.join) { joinUps.set(id, to); if (tries) joinTries.set(id, tries); }
  for (const id of o.crown) crownMarch.add(id);
}

function cancelMarchPreview() {
  previewWanted = null;
  if (!previewShown) return;
  previewShown = null;
  showRoute();
  ui.hint(null);
}

function reinforcementPoint(x: number, z: number) {
  return lv.world.battle_active() && foeNear(lv.world.battle_units_flat(), x, z, 18);
}

function queueMarchPreview(id: number, x: number, z: number) {
  if (marchPreviewUnavailable) return;
  const world = lv.world, revision = world.march_revision();
  const reinforce = reinforcementPoint(x, z) ? id : undefined;
  const battleTick = reinforce === undefined ? null : world.tick();
  const previous = previewWanted ?? previewShown;
  if (previous?.id === id && previous.world === world && previous.revision === revision
      && previous.battleTick === battleTick && previous.request.reinforce === reinforce
      && Math.hypot(previous.request.to[0] - x, previous.request.to[1] - z) < 1) return;
  const units = detUnits(id), pos = lv.field.position(id);
  if (!units || !pos) return;
  previewWanted = { id, world, revision, battleTick, request: { seed: seedBig, units: Uint32Array.from(units), from: [pos.x, pos.z], to: [x, z], reinforce } };
  pumpMarchPreview();
}

function getMarchWorker() {
  if (!marchPreviewWorker) {
    marchPreviewWorker = new Worker(new URL('./march-planner.worker.ts', import.meta.url), { type: 'module' });
    marchPreviewWorker.onmessage = ({ data }: MessageEvent<Float32Array | Uint8Array | null>) => {
      if (armyRouteInFlight) {
        const finished = armyRouteInFlight;
        armyRouteInFlight = null;
        finished.done(data instanceof Uint8Array ? data : null);
        queueMicrotask(pumpMarchPreview);
        return;
      }
      const finished = previewInFlight;
      previewInFlight = null;
      if (!(data instanceof Float32Array)) { stopMarchPreviewWorker(); return; }
      if (finished && previewWanted === finished) {
        previewWanted = null;
        if (finished.id === selectedDet && lv.world === finished.world && selectedKind === null && !pendingBattleOrder) {
          if (finished.revision === finished.world.march_revision() && (finished.request.reinforce === undefined || lv.world.battle_active())) {
            previewShown = finished;
            drawMarchPreview(finished.request, data);
          }
          else queueMarchPreview(finished.id, ...finished.request.to);
        }
      }
      pumpMarchPreview();
    };
    marchPreviewWorker.onerror = stopMarchPreviewWorker;
  }
  return marchPreviewWorker;
}

function pumpMarchPreview() {
  if (armyRouteInFlight || previewInFlight || marchPreviewUnavailable) return;
  while (armyRouteQueue.length && !armyRouteQueue[0].current()) armyRouteQueue.shift()!.done(null);
  const order = armyRouteQueue.shift(), preview = previewWanted;
  if (!order && !preview) return;
  armyRouteInFlight = order ?? null;
  try {
    const worker = getMarchWorker();
    if (order) {
      const snapshot = order.world.snapshot();
      worker.postMessage({ ...order.request, snapshot }, [snapshot.buffer]);
      return;
    }
    if (!preview || selectedDet !== preview.id || lv.world !== preview.world || selectedKind !== null || pendingBattleOrder) { cancelMarchPreview(); return; }
    if (preview.revision !== preview.world.march_revision()) { cancelMarchPreview(); queueMarchPreview(preview.id, ...preview.request.to); return; }
    previewInFlight = preview;
    if (previewWorld !== preview.world || previewRevision !== preview.revision
        || (preview.battleTick !== null && preview.battleTick !== previewBattleTick)) {
      const snapshot = preview.world.snapshot();
      worker.postMessage({ ...preview.request, snapshot }, [snapshot.buffer]);
      previewWorld = preview.world;
      previewRevision = preview.revision;
      previewBattleTick = preview.battleTick;
    } else worker.postMessage(preview.request);
  } catch { stopMarchPreviewWorker(); }
}

function stopMarchPreviewWorker() {
  marchPreviewWorker?.terminate(); marchPreviewWorker = null;
  marchPreviewUnavailable = true; previewInFlight = previewWanted = null; previewWorld = null;
  cancelMarchPreview();
  armyRouteInFlight?.done(null); armyRouteInFlight = null;
  for (const order of armyRouteQueue.splice(0)) order.done(null);
}

function drawMarchPreview(request: MarchPreviewRequest, plan: Float32Array) {
  const [x, z] = request.from, [tx, tz] = request.to;
  const reinforce = request.reinforce !== undefined;
  if (plan[0] !== 1) {
    pathLine.set([x, z, 0, tx, tz, 0], false);
    ui.hint(plan[0] === -10 ? 'There is no fight to reinforce.' : (MARCH_ERRORS[plan[0]] ?? 'No way through to there.'), true);
    return;
  }
  const path = [x, z, 0, ...plan.subarray(5)];
  const stores = lv.world.stocks();
  const { costs, shortage } = crossingSummary(plan[2], plan[3], stores[1], stores[0]);
  pathLine.set(path, !shortage);
  const eta = reinforce && plan[1] === 0 ? 'Joins now' : `ETA ~${arrivalTime(plan[1], TICK_RATE)} at 1×`;
  const order = reinforce ? 'Right-click to reinforce' : 'Right-click to march';
  const bits = [multiDets.length > 1 ? `Army ${selectedDet} · ${order}` : order, eta, costs];
  if (shortage) bits.push(`${shortage} · may wait for supplies`);
  if (path.some((v, i) => i % 3 === 2 && v === 1)) bits.push('Fells trees');
  ui.hint(bits.join(' · '), !!shortage);
}

/** When each army last slowed to keep with its riders or engines (its status says so for a moment after, so it does not flicker as the pace evens out). */
const pacedAt = new Map<number, number>();
function updateDets() {
  const f = lv.world.det_flat(), pace = lv.world.det_pace_flat(), list: { id: number; units: number[]; text: string; selected: boolean; leftWp: number }[] = [];
  for (let o = 0, i = 0; o < f.length; o += 17, i++) {
    const st = f[o + 8], regroup = st === 1 && f[o + 10] === 0;   // the soldiers are there, their riders and engines (who march apart) still on the way
    const engines = f[o + 7] + f[o + 16] > 0;
    const state = regroup ? 'Waiting for its riders and engines'
      : (pace[i] ? (pacedAt.set(f[o], performance.now()), true) : performance.now() - (pacedAt.get(f[o]) ?? -1e9) < 3000) && (st === 1 || st === 7) ? `${STATE_TEXT[st]} at the pace of its ${engines ? 'siege engines' : 'riders'}`
      : STATE_TEXT[st] + (st === 3 || st === 2 ? ` (${Math.round(f[o + 11] * 100)}%)` : '');
    list.push({ id: f[o], units: [f[o + 3], f[o + 4], f[o + 5], f[o + 6], f[o + 7], f[o + 16]], text: state, selected: multiDets.includes(f[o]), leftWp: f[o + 10] });
  }
  ui.setDets(list);
  const picked = list.filter(d => d.selected);
  if (picked.length && !lv.world.battle_active()) {
    const units = [0, 0, 0, 0, 0, 0]; for (const d of picked) d.units.forEach((n, k) => { units[k] += n; });
    commandScreen().setSelection({ title: picked.length > 1 ? `${picked.length} armies` : `Army ${picked[0].id}`, units, state: picked.length > 1 ? '' : picked[0].text, armies: picked.length },
      act => { const ids = multiDets.slice(); if (act === 'recall') void orderArmies(ids, orderRecall); else if (act === 'merge') mergeSelected(ids); else ids.forEach(id => detAction(act, id)); });
  } else cmdScreen?.setSelection(null, () => {});
  if (multiDets.some(id => !list.some(d => d.id === id))) { multiDets = multiDets.filter(id => list.some(d => d.id === id)); selectedDet = multiDets[0] ?? null; lv.field.select(multiDets); if (selectedDet === null) pathLine?.set(null); }
}

function detUnits(id: number): number[] | null {
  const f = lv.world.det_flat(); for (let o = 0; o < f.length; o += 17) if (f[o] === id) return [f[o + 3], f[o + 4], f[o + 5], f[o + 6], f[o + 7], f[o + 16]]; return null;
}

async function plannedArmyOrder(id: number, x: number, z: number, mode: ArmyRouteRequest['mode'], ax = 0, az = 0, valid = () => true): Promise<number | null> {
  const world = lv.world, token = Symbol();
  pendingArmyOrders.set(id, token);
  const current = () => lv.world === world && replay?.target !== lv && pendingArmyOrders.get(id) === token && valid();
  try {
    if (!current()) return null;
    for (let attempt = 0; attempt < 2 && !marchPreviewUnavailable; attempt++) {
      const routes = await new Promise<Uint8Array | null>(done => {
        armyRouteQueue.push({ world, request: { id, x, z, mode, seed: seedBig }, current, done });
        pumpMarchPreview();
      });
      if (!current()) return null;
      if (!routes) break;
      const code = world.apply_prepared_army_order(routes, id, x, z, mode, ax, az);
      if (code !== -11) return code;
    }
    if (mode === 1) return world.det_defend(id);
    if (mode === 3) return world.det_recall(id);
    return world.det_march(id, x, z, mode === 2, ax, az);
  } finally {
    if (pendingArmyOrders.get(id) === token) pendingArmyOrders.delete(id);
  }
}

async function orderArmies(ids: number[], order: (id: number, index: number) => Promise<boolean>) {
  if (!ids.length) return 0;
  cancelMarchPreview();
  const world = lv.world;
  const status = window.setTimeout(() => ui.toast(ids.length === 1 ? 'Planning the march…' : 'Planning the marches…', 'info'), 350);
  try {
    const sent = (await Promise.all(ids.map(order))).filter(Boolean).length;
    if (sent && lv.world === world) { lv.afterTick(); showRoute(); updateDets(); updateHud(); }
    return sent;
  } finally { clearTimeout(status); }
}

async function orderMarch(id: number, tx: number, tz: number) {
  joinUps.delete(id);
  const r = await plannedArmyOrder(id, tx, tz, 0);
  if (r === null) return false;
  if (r !== 0) { ui.toast(MARCH_ERRORS[r] ?? 'No route there.', 'bad'); sound.error(); return false; }
  attackTargets.delete(id); commit({ op: 'march', idx: id, x: tx, y: tz }); sound.click(); fx.burst(tx, tz, false);
  return true;
}

function detAction(a: string, id: number) {
  const w = lv.world, u = detUnits(id); if (!u) return;
  if (a === 'select') { selectDet(selectedDet === id && multiDets.length === 1 ? null : id); return; }
  pendingArmyOrders.delete(id); joinUps.delete(id);
  if (a === 'halt') { w.det_halt(id); attackTargets.delete(id); commit({ op: 'halt', idx: id }); }
  else if (a === 'recall') { void orderArmies([id], orderRecall); return; }
  else if (a === 'split') {
    if (u.reduce((s, n) => s + n, 0) < 2) { ui.toast('This army is too small to split.', 'info'); return; }
    ui.openSplit(u, take => {
      const world = lv.world;
      if (world !== w || !detUnits(id)) return true;
      const nid = world.det_split(id, Uint32Array.from(take)); if (!nid) { ui.toast('This army cannot be split like that.', 'bad'); return false; }
      commit({ op: 'split', idx: id, units: take }); ui.toast('The army split in two. Select either half and give it its own orders.', 'good');
      lv.afterTick(); showRoute(); updateDets(); updateHud();
      return true;
    }, paceParts(u).length > 1 ? () => { if (lv.world === w && detUnits(id)) splitByPace(id); } : null);
    return;
  } else if (a === 'pace') { splitByPace(id); return; }
  else if (a === 'merge') {
    // with other armies selected too, it joins the nearest of those; otherwise the nearest of all. Close by it merges at once; further off it marches over and merges when it gets there
    const at = detPos(id); if (!at) return;
    const own = detIds(), others = (multiDets.includes(id) && multiDets.length > 1 ? multiDets : own).filter(o => o !== id && own.includes(o));
    let best = 0, bd = Infinity;
    for (const o of others) { const p = detPos(o); if (!p || p.fighting) continue; const d = Math.hypot(p.x - at.x, p.z - at.z); if (d < bd) { bd = d; best = o; } }
    if (!best) { ui.toast('There is no other army to merge with.', 'info'); return; }
    if (!joinArmy(id, best)) return;
  }
  lv.afterTick(); showRoute(); updateDets(); updateHud();
}

async function orderRecall(id: number) {
  const code = await plannedArmyOrder(id, 0, 0, 3);
  if (code === null) return false;
  if (code !== 0) { ui.toast(MARCH_ERRORS[code] ?? 'No route home.', 'bad'); return false; }
  attackTargets.delete(id); commit({ op: 'recall', idx: id }); ui.toast('The army is marching home.', 'info');
  return true;
}

/** Within this distance two armies merge at once (the core's limit, `det_merge_inner`). */
const MERGE_REACH = 10;
/** Our own field armies (not allied guests, who take no orders from us). */
function detIds(): number[] { const f = lv.world.det_flat(), ally = lv.world.det_ally_flat(), ids: number[] = []; for (let o = 0, i = 0; o < f.length; o += 17, i++) if (!ally[i]) ids.push(f[o]); return ids; }
function detPos(id: number): { x: number; z: number; st: number; fighting: boolean } | null {
  const f = lv.world.det_flat(); for (let o = 0; o < f.length; o += 17) if (f[o] === id) return { x: f[o + 1], z: f[o + 2], st: f[o + 8], fighting: f[o + 8] === 8 }; return null;
}
/** The parts of an army that march at different paces: the foot soldiers, the riders, the siege engines (each as the units it takes). */
function paceParts(u: readonly number[]): number[][] {
  return [[u[0], u[1], u[2], 0, 0, 0], [0, 0, 0, u[3], 0, 0], [0, 0, 0, 0, u[4], u[5]]].filter(p => p.some(n => n > 0));
}
/** Split an army into one army for each pace (foot, riders, engines). Each goes on with the orders it had, at its own speed. */
function splitByPace(id: number) {
  const u = detUnits(id); if (!u) return;
  const parts = paceParts(u);
  if (parts.length < 2) { ui.toast('Everybody in this army marches at the same pace.', 'info'); return; }
  const made: number[] = [];
  for (const take of parts.slice(1)) {
    const nid = lv.world.det_split(id, Uint32Array.from(take));
    if (!nid) break;
    commit({ op: 'split', idx: id, units: take }); made.push(nid);
  }
  if (!made.length) { ui.toast('This army cannot be split now.', 'bad'); return; }
  const names = parts.slice(1, made.length + 1).map(p => p[3] ? 'the riders' : 'the siege engines');
  ui.toast(`Split by pace: ${names.join(' and ')} now march as ${made.length === 1 ? 'an army' : 'armies'} of their own, at their own speed.`, 'good');
  lv.afterTick(); showRoute(); updateDets(); updateHud();
}
/** Army `id` joins army `to`: at once when they stand together, otherwise it marches over and merges when it gets there (see `checkJoinUps`). True when merged now. */
function joinArmy(id: number, to: number): boolean {
  const a = detPos(id), b = detPos(to); if (!a || !b) return false;
  if (Math.hypot(a.x - b.x, a.z - b.z) <= MERGE_REACH && lv.world.det_merge(to, id)) {
    pendingArmyOrders.delete(to); joinUps.delete(to);
    commit({ op: 'merge', idx: to, kind: id });
    if (multiDets.includes(id)) { multiDets = multiDets.filter(o => o !== id); if (!multiDets.includes(to)) multiDets.push(to); selectedDet = multiDets[0] ?? null; lv.field.select(multiDets); }
    ui.toast(`Army ${id} joined army ${to}.`, 'good');
    return true;
  }
  void orderArmies([id], async i => { const ok = await orderMarch(i, b.x, b.z); if (ok) { joinUps.set(i, to); joinTries.delete(i); ui.toast(`Army ${i} marches to join army ${to}.`, 'info'); } return ok; });
  return false;
}
/** Merge the selected armies into one: the others join the first. */
function mergeSelected(ids: number[]) {
  const [to, ...rest] = ids; if (to === undefined || !rest.length) return;
  for (const id of rest) { pendingArmyOrders.delete(id); joinArmy(id, to); }
  lv.afterTick(); showRoute(); updateDets(); updateHud();
}
/** Armies sent to join another merge with it once they are there; if the other army is gone or went into a fight, the order lapses. */
function checkJoinUps() {
  for (const [id, to] of joinUps) {
    const a = detPos(id), b = detPos(to);
    if (!a || !b || a.fighting || b.fighting) { joinUps.delete(id); continue; }
    const d = Math.hypot(a.x - b.x, a.z - b.z);
    if (d <= MERGE_REACH) {
      if (lv.world.det_merge(to, id)) {
        joinUps.delete(id); pendingArmyOrders.delete(id);
        commit({ op: 'merge', idx: to, kind: id });
        if (multiDets.includes(id)) { multiDets = multiDets.filter(o => o !== id); if (!multiDets.includes(to)) multiDets.push(to); selectedDet = multiDets[0] ?? null; lv.field.select(multiDets); }
        ui.toast(`Army ${id} joined army ${to}.`, 'good');
      }
    } else if (a.st === 0 || a.st === 5 || a.st === 10) {
      // it got there but the other army had moved on: it follows to where that army now stands, twice at most
      joinUps.delete(id);
      const tries = (joinTries.get(id) ?? 0) + 1;
      if (tries > 2 || !(b.st === 0 || b.st === 10)) { joinTries.delete(id); ui.toast(`Army ${id} could not catch up with army ${to}.`, 'info'); continue; }
      void orderArmies([id], async i => { const ok = await orderMarch(i, b.x, b.z); if (ok) { joinUps.set(i, to); joinTries.set(i, tries); } return ok; });
    }
  }
}

/** Marching armies that have reached an enemy village go in. */
function checkArrivals() {
  const f = lv.world.det_flat();
  for (let o = 0; o < f.length; o += 17) {
    if (f[o + 8] !== 5) continue;
    const id = f[o], key = attackTargets.get(id), r = key ? rivals.get(key) : null;
    if (pendingArmyOrders.has(id) || visitOnArrival.has(id)) continue;
    if (!key || !r) { lv.world.det_halt(id); commit({ op: 'halt', idx: id }); attackTargets.delete(id); ui.toast('The village you marched on is no longer in this world.', 'info'); continue; }
    const ally = isAlly(key);
    if (!ally && lv.world.feudal_peace(tagOf(key))) {
      lv.world.det_halt(id); commit({ op: 'halt', idx: id }); attackTargets.delete(id);
      ui.toast(`Your army halts under the peace with ${r.name}.`, 'info');
      continue;
    }
    const u = detUnits(id)!, sent = ally ? lv.world.det_send_to(id, tagOf(key)) : lv.world.det_attack_to(id, tagOf(key));   // (that village's contingent: see the `return` with its tag)
    if (sent.length && ally) {   // an army that marched to an ally comes to help, not to attack: the ally decides whether to let it in (see receiveAid)
      attackTargets.delete(id);
      if (r.ai) {
        commit({ op: 'sendaid', idx: id, to: key, units: u });
        if (r.village.world.host_guests(myTag(), Uint32Array.from(sent))) sendFeudal(r, 20, 0);
        else returnRefusedArmy(Array.from(sent), key);
        continue;
      }
      if (!r.online) {
        commit({ op: 'sendaid', idx: id, to: key, units: u });
        returnRefusedArmy(Array.from(sent), key);
        ui.toast(`${r.name} is away and cannot take your soldiers in. They come home.`, 'info');
        continue;
      }
      commit({ op: 'sendaid', idx: id, to: key, units: u }); ui.toast(`Your soldiers reach ${r.name} and wait to be let in.`, 'good');
    } else if (sent.length) {
      attackTargets.delete(id); commit({ op: 'sendatk', idx: id, to: key, units: u });
      if (r.online) ui.toast(`Your army attacks ${r.name}!`, 'good');
      else attackAway(r, u);
    }
  }
}

/** Villages whose owner has left but whose village stays in the world are fought over here, on our copy of it: the fight is against their towers, walls and soldiers as they stood
 *  when they left. The battle runs a tick at a time (see `stepLocal`), and the report that ends it brings our survivors home with the loot, as with an online defender. */
const awayFights = new Set<string>();
/** `key`: the village they went to, so only that contingent comes home (audit A1.4). */
function returnRefusedArmy(units: number[], key: string) {
  if (units.length > 6 || units.some(n => n < 0) || !units.some(n => n > 0)) return false;
  const tag = tagOf(key);
  lv.world.return_refused_army_from(tag, Uint32Array.from(units));
  void commit({ op: 'return', kind: 1, units, tag });
  updateHud();
  return true;
}

function attackAway(r: Rival, u: number[]) {
  const angle = Math.atan2(lv.oz - r.village.oz, lv.ox - r.village.ox);
  const tech = lv.world.military_tech();
  if (r.village.world.start_raid_equipped(angle, Uint32Array.from(u), myTag(), tech)) { if (!r.ai) { awayFights.add(r.key); r.forked = true; r.sync = 'under your attack'; } r.village.afterTick(); ui.toast(r.ai ? `Your army attacks ${r.name}'s village and its defences!` : `${r.name} is away. Your army attacks their village and its defences!`, 'good'); }
  else if (r.village.world.battle_active() && r.village.world.battle_tag() === myTag() && r.village.world.battle_reinforce_equipped(myTag(), Uint32Array.from(u), tech)) { if (!r.ai) { awayFights.add(r.key); r.forked = true; r.sync = 'under your attack'; } r.village.afterTick(); ui.toast(`More of your soldiers join the fight at ${r.name}'s village.`, 'good'); }
  else { returnRefusedArmy(u, r.key); ui.toast(`${r.name}'s village cannot be attacked just now. Your army comes home.`, 'info'); }
}

/** A rival sent soldiers against us: start the fight in our own (authoritative) village. */
/** `sent` is what their sendatk took out of the field on our copy of their village: the units written into the command are only a claim (audit A1.2). */
function defendAgainst(att: Rival, sent: number[] | undefined): 'raid' | 'reinforce' | 'refuse' | 'none' {
  const u = attackUnits(sent);
  if (!u) { console.warn(`${att.name} sent an attack with no army behind it (on our copy of their village); it was ignored.`); return 'none'; }
  const angle = Math.atan2(att.village.oz - lv.oz, att.village.ox - lv.ox), tag = tagOf(att.key), tech = att.village.world.military_tech();
  watch.observe(performance.now(), document.hidden);
  if (!watch.away && lv.world.start_raid_equipped(angle, Uint32Array.from(u), tag, tech)) {
    commit({ op: 'raid', from: att.key, units: u, angle, tag, tech });
    for (const relative of rivals.values()) {
      if (relative !== att && lv.world.feudal_peace(tagOf(relative.key))) sendFeudal(relative, 14, tag);
    }
    ui.toast(`${att.name} attacks your village!`, 'bad');
    lv.afterTick(); return 'raid';
  }
  else if (lv.world.battle_active() && lv.world.battle_tag() === tag && lv.world.battle_reinforce_equipped(tag, Uint32Array.from(u), tech)) { commit({ op: 'reinforce', from: att.key, units: u, tag, tech }); ui.toast(`${att.name} sends more soldiers into the fight!`, 'bad'); lv.afterTick(); return 'reinforce'; }
  commit({ op: 'refuse', to: att.key, units: u });
  return 'refuse';
}

/** A battle finished in a rival's village. If we were the attacker, our survivors come home with the loot. */
function onRivalReport(key: string, rep: number[]) {
  if (rep[2]) ledger.record(rep[2], rep.slice(6, 12), rep.slice(12, 12 + RES.length));
  const [, won, tag, left, , , , ] = rep;
  void won; void left;
  if (tag !== myTag()) return;
  const surv = rep.slice(6, 12), loot = rep.slice(12, 12 + RES.length), r = rivals.get(key);
  const from = tagOf(key);   // only the army that went there comes home (audit A1.4)
  lv.world.return_army_from(from, Uint32Array.from(surv), Int32Array.from(loot));
  commit({ op: 'return', units: surv, loot, tag: from });
  const gold = loot[8];
  ui.toast(rep[1] ? `Your army was destroyed at ${r?.name ?? 'the enemy village'}.` : `Victory! Your army returns from ${r?.name ?? 'battle'} with ${gold} gold and other spoils.`, rep[1] ? 'bad' : 'good');
  updateHud();
}

function onLocalReport(rep: number[]) {
  if (rep[2]) ledger.record(rep[2], rep.slice(6, 12), rep.slice(12, 12 + RES.length));
  aiReport(rep);
  if (lv.world.last_report_bought()) return;   // paid off: the purchase was reported when it happened (see EV_BRIBED), nothing was won or lost
  const [, won, tag, , dead, lost] = rep;
  const br = reportBoss(rep);
  if (br) { const line = reportLine(bosses, br, !!won), good = br.fell || (won && !br.lair); ui.log(line, good ? 'good' : 'bad', Number(lv.world.tick())); ui.toast(line, good ? 'good' : 'bad'); if (br.lair) { updateHud(); return; } }
  const who = tag === 0 ? 'The bandits' : 'The invaders';
  ui.log(won ? `${who} were driven off. ${dead} defenders fell.` : `${who} plundered the village. ${lost} buildings were lost.`, won ? 'good' : 'bad', Number(lv.world.tick()));
  if (tag !== 0 && !won) ui.toast('Your village was sacked!', 'bad');
}

/** Villages whose owner left stay in the world, but only one village can stand on a site: when somebody (the same player under a new key, or a newcomer) settles where an away village
 *  is, or two away villages share a site, the old copies are dropped and the one that is lived in (or the most built) stays. */
function pruneGhosts() {
  const bySite = new Map<number, Rival[]>();
  for (const r of rivals.values()) { const l = bySite.get(r.site); if (l) l.push(r); else bySite.set(r.site, [r]); }
  for (const list of bySite.values()) {
    if (list.length < 2) continue;
    list.sort((a, b) => Number(b.online) - Number(a.online) || b.village.world.building_count() - a.village.world.building_count() || b.tick - a.tick);
    for (const r of list.slice(1)) {
      if (r.online) continue;   // never drop somebody who is here
      r.village.dispose(); rivals.delete(r.key); villagesChanged(); awayFights.delete(r.key); room?.forget(r.key);
      for (const [peer, key] of [...byPeer]) if (key === r.key) byPeer.delete(peer);
    }
  }
}

/** A new neighbour: an invisible path is chained from the edge of our city to theirs, which armies then march along (the core works it out from our own paths and the land between). */
function chainTo(r: Rival) {
  const x = r.village.ox, z = r.village.oz;
  if (lv.world.link_exists(x, z)) return;
  if (lv.world.link_village(x, z) === 0) commit({ op: 'link', x, y: z });
}

function updatePeers() {
  pruneGhosts();
  const compass = (dx: number, dz: number) => ['E', 'SE', 'S', 'SW', 'W', 'NW', 'N', 'NE'][((Math.round(Math.atan2(dz, dx) / (Math.PI / 4)) % 8) + 8) % 8];
  const rows = [...rivals.values()].map(r => {
    const dx = r.village.ox - lv.ox, dz = r.village.oz - lv.oz, dist = Math.hypot(dx, dz);
    return { dist, row: { key: r.key, name: r.name + (r.online ? '' : r.ai ? ' (computer)' : ' (away)'), where: `${compass(dx, dz)} ${Math.round(dist / 10) * 10}`, pop: r.village.world.population(), buildings: r.village.world.building_count(), sync: r.sync + (r.online && r.link && r.link !== 'good' ? ' · connection unstable' : r.online && r.ping != null ? ` · ${r.ping} ms` : ''), busy: r.village.world.battle_active(), online: r.online, ...relOf(r.key), ...standing(r) } };
  });
  rows.sort((a, b) => Number(b.row.online) - Number(a.row.online) || a.dist - b.dist);   // villages with somebody at home first, then by distance
  const cdx = 2300 - lv.ox, cdz = -lv.oz;
  ui.setPeers(rows.map(x => x.row), worldName, royal ? { name: ROYAL_NAME, where: `${compass(cdx, cdz)} ${Math.round(Math.hypot(cdx, cdz) / 10) * 10}`, pop: royal.world.population(), buildings: royal.world.building_count() } : null);
  if (lv.view.setForeignFlags(foreignFlags().map(x => x.flag))) lv.syncFull();   // (the embassies were taken down to be drawn with the new flags: draw them now)
}
/** A computer city has no flag of its own design: it flies one made from its name, the same on every screen and in every session. */
const computerFlags = new Map<string, Flag>();
function computerFlag(key: string): Flag {
  let f = computerFlags.get(key);
  if (!f) { let h = 2166136261; for (const c of key) h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0; f = randomFlag(() => { h = (Math.imul(h, 1664525) + 1013904223) >>> 0; return h / 4294967296; }); computerFlags.set(key, f); }
  return f;
}
/** The flags of the other cities, nearest first (their villages' own flags: the embassy flies them). */
function foreignFlags(): { name: string; flag: Flag }[] {
  const out: { name: string; flag: Flag; dist: number }[] = [];
  for (const r of rivals.values()) { const flag = unpackFlag(r.village.world.style()) ?? (r.ai ? computerFlag(r.key) : null); if (flag) out.push({ name: r.name, flag, dist: Math.hypot(r.village.ox - lv.ox, r.village.oz - lv.oz) }); }
  return out.sort((a, b) => a.dist - b.dist);
}


// ---------- replay and spectating ----------
interface ReplaySession { r: Replay<Cmd>; target: Village; key: string; playing: boolean; rate: number; goal: number; bar: ReplayBar; label: string }
let replay: ReplaySession | null = null;

/** Show a world on a village's screen representation, the way a loaded history is shown. */
function showWorld(v: Village, w: World, resetTerrain = false) {
  v.setWorld(w);
  if (resetTerrain) { terrain.resetPads(); for (const x of allVillages()) if (x !== v) refreshTerrain(x.world); }
  refreshTerrain(w); v.syncFull(); v.markCaughtUp(); v.afterTick(); v.markCaughtUp(); forestDirtyFlag = true; rebuildForest();
}

/** Watch a history: your own (key '') or another player's, as we hold it. */
function startReplay(key: string) {
  if (replay) return;
  const own = key === '', r = own ? null : rivals.get(key);
  if (!own && !r) return;
  if (r?.ai) { ui.toast(`${r.name}'s village is run by the computer: there is no history to replay.`, 'info'); return; }
  if (own && [...rivals.values()].some(x => x.online)) { ui.toast("To replay your own history you need to be alone in the world: your village is paused while you watch. You can watch another player's history at any time.", 'info'); return; }
  const cmds: Cmd[] = own ? validSavedLog(myLog).map(x => x.cmd) : r!.log.slice();
  if (!cmds.length) { ui.toast('There is no history to watch yet.', 'info'); return; }
  const target = own ? lv : r!.village, o = siteOrigin(own ? mySite : r!.site);
  const src = { make: () => World.new_legacy(seedBig, o.x, o.z), apply: applyCmd, cmds };
  const end = own ? Number(lv.world.tick()) : r!.tick;
  const rp = new Replay<Cmd>(src, end);
  rp.onWorld = w => showWorld(target, w, true);
  const label = own ? 'Your village' : r!.name;
  const sess: ReplaySession = { r: rp, target, key, playing: true, rate: 120, goal: 0, label, bar: null as unknown as ReplayBar };
  sess.bar = showReplayBar(label, rp.end, {
    toggle: () => { if (sess.goal >= rp.end) sess.goal = 0; sess.playing = !sess.playing; },
    seek: t => { sess.goal = t; sess.playing = false; },
    rate: v => { sess.rate = v; },
    exit: () => stopReplay(),
  });
  replay = sess; selectBuilding(null); showWorld(target, rp.world, true);
  ui.toast(own ? 'Replaying your village from the first day. Your village is paused; leave the replay to carry on.' : `Watching ${label}'s history. Your own village keeps running.`, 'info');
}

function stopReplay() {
  const s = replay; if (!s) return; replay = null; s.bar.remove();
  // rebuild the live village from its whole history, exactly as loading a save does
  const own = s.key === '', r = own ? null : rivals.get(s.key);
  const o = siteOrigin(own ? mySite : r?.site ?? mySite);
  const cmds: Cmd[] = own ? validSavedLog(myLog).map(x => x.cmd) : (r?.log ?? []);
  const to = own ? s.r.end : r?.tick ?? 0;
  const live = new Replay<Cmd>({ make: () => World.new_legacy(seedBig, o.x, o.z), apply: applyCmd, cmds }, to);
  live.advanceTo(to);
  showWorld(s.target, live.world, true);
  if (r) { r.track.reset(cmds.map(c => c.op)); r.forked = false; }
  if (own) acc = 0;
  ui.toast('Back in the game.', 'good'); updateHud(); updatePeers();
}

function tickReplay(dt: number) {
  const s = replay!;
  if (s.playing) { s.goal = Math.min(s.r.end, s.goal + s.rate * dt); if (s.goal >= s.r.end) s.playing = false; }
  const out = s.r.advanceTo(s.goal, 10);
  if (out.applied) { refreshTerrain(s.r.world); s.target.syncFull(); }
  s.target.afterTick();
  s.bar.update(s.r.tick, s.r.end, s.playing);
}

/** Running as a Home Screen app on iPhone or iPad (`navigator.standalone` exists only there). Elsewhere an installed app shares the browser's storage. */
const isInstalledApp = () => (navigator as unknown as { standalone?: boolean }).standalone === true;

// ---------- start ----------
async function startGame(name: string, username: string, pve = false) {
  const openedAt = Date.now();
  ui.setMilitaryUpgrades(JSON.parse(military_upgrades()));
  if (started) return; started = true; pveMode = pve; computerVillages = true;
  if (pve) ui.setSolo();
  worldName = cleanWorld(name); seedBig = hashSeed(worldName); history.replaceState(null, '', withWorld(location.href, worldName)); myName = cleanName(username);
  try { localStorage.setItem('flanders:name', myName); } catch { /* ignore */ }
  ui.setOwner(myName);
  sound.start(); ui.setMuteIcon(sound.muted);
  ui.beginLoading(); await nextFrame();
  identity = await Identity.load(slot);
  const flat = village_sites(seedBig); sites = [];
  for (let i = 0; i < flat.length; i += 2) sites.push({ x: flat[i], z: flat[i + 1] });
  sites.sort((a, b) => Math.hypot(a.x, a.z) - Math.hypot(b.x, b.z));

  // no real graphics card (the browser draws on the CPU): start on the low preset, without antialiasing, unless the player has chosen settings of their own
  const gpuName = rendererName(), softwareGpu = isSoftwareRenderer(gpuName); softwareRendering = softwareGpu;
  const autoLow = softwareGpu && !playerChoseSettings();
  if (autoLow) setSettings({ quality: 'software', antialias: false }, false);   // for this visit only: not saved as the player's choice (the Software preset: audit 12c)
  // graphics built into the processor start on Medium (shorter tree distance, smaller shadows, no rich near trees), also for this visit only
  else if (isIntegratedGpu(gpuName) && !playerChoseSettings()) setSettings({ quality: 'medium' }, false);
  // a phone or tablet: fewer pixels, no multisampling, a frame rate limit (see device.ts); the player's own settings still win
  const touch = touchDefaults(deviceClass());
  if (touch && !softwareGpu && !playerChoseSettings()) { const { quality, ...rest } = touch; setSettings({ quality }, false); setSettings(rest, false); }   // two steps: a preset would overwrite the pixel cap
  renderer = new THREE.WebGLRenderer({ canvas: ui.canvas, antialias: wantAntialias(devicePixelRatio), powerPreference: 'high-performance' });
  if (softwareGpu) ui.toast(!autoLow ?'No graphics card is drawing the game (the browser draws it on the processor): the Low display preset runs much faster.' : 'No graphics card is drawing the game, so it starts on Low display settings. Change them under Settings.', 'info');
  renderer.setPixelRatio(pixelRatio(devicePixelRatio, 1)); renderer.setSize(viewW(), viewH());
  renderer.shadowMap.enabled = true; renderer.shadowMap.type = THREE.PCFShadowMap; renderer.shadowMap.autoUpdate = false;   // Atmosphere schedules shadow redraws
  renderer.toneMapping = gradeInstalled() ? THREE.CustomToneMapping : THREE.NeutralToneMapping;   // exposure: set by the Atmosphere for the time of day
  scene = new THREE.Scene(); scene.matrixAutoUpdate = false;   // the scene itself never moves: with its matrix 'dirty' every frame, every object below was re-multiplied every frame
  ui.progress(10, 'Painting the sky…'); await nextFrame();
  atmo = new Atmosphere(scene, renderer);
  ui.progress(22, 'Raising the mountains…'); await nextFrame();
  // the core's heights and trees are the heavy part of the ground and the forest: fetched a few rows at a time so the page keeps painting
  const land = await collectInSlices(NV, (a, b) => terrain_land_rows(seedBig, -HALF, -HALF, NV, STEP, a, b), 4, { onProgress: f => ui.progress(22 + Math.round(f * 8), 'Raising the mountains…') });
  terrain = new Terrain(seedBig, land);
  scene.add(terrain.mesh, terrain.water, terrain.riverWater);
  tunnels = new Tunnels(terrain, tunnels_flat(seedBig)); scene.add(tunnels.group);
  rig = new CameraRig(ui.canvas, terrain, e => touchPreviewHit(e) || selectedKind === PAINT_TOOL || wallBrush() !== null || (selectedKind !== null && !!PEN_SPACING[selectedKind] && penShape !== 'path'));
  post = new PostChain(renderer, scene, rig.cam, wantAntialias(devicePixelRatio) ? 4 : 0);   // image effects (render/post.ts): off until the settings switch them on
  ui.progress(38, 'Planting the forests…'); await nextFrame();
  const treeRows = trees_in_row_count(-HALF, HALF);
  const treeData = await collectInSlices(treeRows, (a, b) => trees_in_rows(seedBig, -HALF, -HALF, HALF, a, b), 4, { onProgress: f => ui.progress(38 + Math.round(f * 8), 'Planting the forests…') });
  forest = new Forest(seedBig, terrain, treeData); scene.add(forest.group);
  ui.progress(50, 'Waking the animals…'); await nextFrame();
  grass = new GrassTufts(terrain); scene.add(grass.mesh);
  birds = new Birds(terrain); scene.add(birds.mesh); leaves = new FallingLeaves(); scene.add(leaves.mesh); rain = new Rain(); scene.add(rain.mesh); scene.add(mist.group); mist.setBase(natural_river_level());
  wildlife = new Wildlife(seedBig, terrain, forest.all, Array.from(village_sites(seedBig))); scene.add(wildlife.group);
  crowd = new Crowd(); scene.add(crowd.group);
  travellers = new Travellers(terrain); scene.add(travellers.group);
  // phones and tablets: the moving crowds cast no shadows, and the shadow map follows the remaining movers less often (see device.ts `touchLimits`)
  const limits = touchLimits(deviceClass());
  if (!limits.crowdShadows) { for (const g of [crowd.group, wildlife.group, travellers.group]) g.traverse((o: THREE.Object3D) => { o.castShadow = false; }); atmo.shadowActorScale = 2; }
  fx = new Effects2(terrain); scene.add(fx.group, fx.light); addLampLights();
  effects = new Effects(); scene.add(effects.group);
  covInit(); selRing = new SelectionMark(terrain); growRing = new SelectionMark(terrain, 0x9dffb0); scene.add(selRing, growRing, borderRing);
  for (let i = 0; i < 8; i++) { const r = new SelectionMark(terrain, 0xff6a5a); blockRings.push(r); scene.add(r); }
  pathLine = new PathLine(terrain); scene.add(pathLine.mesh);
  coCtl = new CompanyControl(scene, terrain, () => rig.cam, coBattle, sendCoOrders, k => unitIcon(k, 14), t => ui.toast(t, 'info'));
  rig.rightDraws = () => coCtl.wantsRight();
  penPreview = new PenPreview(terrain); scene.add(...penPreview.objects);
  snapGhost = new PenPreview(terrain, 1); scene.add(...snapGhost.objects); stairGhost = new BoxGhost(); scene.add(...stairGhost.objects);
  worldShips = new WorldShips(terrain); scene.add(worldShips.group);
  // containers that never move: computed once instead of every frame (see render/static.ts)
  freeze(tunnels.group, wildlife.group, crowd.group, travellers.group, fx.group, effects.group, worldShips.group);
  minimap = new Minimap(ui.minimap, terrain); bigMap = new Minimap(ui.bigmap, terrain, 900); minimap.tunnels = bigMap.tunnels = tunnels.list;
  ghostRing = new THREE.Mesh(new THREE.RingGeometry(0.9, 1, 56).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: 0x66ff88, transparent: true, opacity: 0.9, polygonOffset: true, polygonOffsetFactor: -4, polygonOffsetUnits: -4 }));
  ghostRing.visible = false; ghostRing.renderOrder = 9; scene.add(ghostRing);
  // the level-ground tool's preview: a flat disc at the height the patch would be levelled to, blue where earth is added and orange where it is cut away
  levelDisc = new THREE.Mesh(new THREE.CircleGeometry(1, 56).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: 0x5fb3ff, transparent: true, opacity: 0.32, depthWrite: false, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -3, polygonOffsetUnits: -3 }));
  levelDisc.visible = false; levelDisc.renderOrder = 8; scene.add(levelDisc);
  builderRangeRing = new THREE.Mesh(new THREE.RingGeometry(0.9, 1, 96).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: 0x8fd6ff, transparent: true, opacity: 0.58, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -3, polygonOffsetUnits: -3 }));
  builderRangeRing.visible = false; builderRangeRing.renderOrder = 8; scene.add(builderRangeRing);
  anchorGhost = new AnchorGhost(terrain); scene.add(anchorGhost.group);

  shared = {
    scene, terrain, wildlife, fx, radii, forest,
    terrainChanged: v => { refreshTerrain(v.world); },
    terrainBox: (v, box) => { refreshTerrain(v.world, box); },
    forestDirty: () => { forestDirtyFlag = true; },
    crowdShadows: limits.crowdShadows,
  };

  ui.progress(50, 'Mapping the roads…'); await nextFrame();
  // The army navigation grid (a few seconds of work) is needed by the first road link or field army, and so by the first command a history replays: build it first,
  // a slice at a time so the page keeps painting. (Left to the first command, it froze the whole page for seconds and Chrome offered to kill the tab.)
  try { getMarchWorker().postMessage({ warm: seedBig }); } catch { stopMarchPreviewWorker(); }
  await warmNavigationInSlices(warm_navigation_step, seedBig, { onProgress: f => ui.progress(50 + Math.round(f * 9), 'Mapping the roads…') });
  ui.progress(60, 'Gathering your villagers…'); await nextFrame();
  // your village: restore from the last visit, or found a new one
  type SavedFile = { site: number; name: string; log: Signed[]; savedAt: number; tick: number; steward?: StewardMode; paused?: boolean; v?: number; rules?: string; epoch?: number; restartedAt?: number | null; orders?: unknown };
  let saved: SavedFile | null = null;
  let loggedTargets = new Map<number, string>();
  try { saved = await migrateSave(saveStore, localStorage, saveKey()) as SavedFile | null; } catch { /* ignore */ }
  try { void navigator.storage?.persist?.(); } catch { /* not offered: the browser may clear the village under storage pressure */ }
  let storedAtLoad = 0;
  if (saved && Array.isArray(saved.log)) {   // commands a pagehide left unsaved, or unsigned, last time
    const n0 = storedAtLoad = saved.log.length;
    saved.log = await takePending<Cmd>(localStorage, saveKey(), saved.log, c => identity.sign(c));
    if (saved.log.length > n0) console.info(`${saved.log.length - n0} commands that were not saved when the page closed were added to your history.`);
  }
  mySite = saved && saved.site < sites.length ? saved.site : 0;
  try { myRules = rules_fingerprint(seedBig); ui.setRules(myRules); } catch { /* without a fingerprint other players cannot tell our build */ }
  const o = siteOrigin(mySite);
  let w = World.new_legacy(seedBig, o.x, o.z);
  if (saved) {
    const entries = validSavedLog(saved.log);
    for (const s of entries) { myLog.push(s.signed); cmdN = Math.max(cmdN, s.cmd.n + 1); }
    loggedTargets = attackTargetsFromLog(entries.map(e => e.cmd));
    storedN = Math.min(storedAtLoad, myLog.length); if (myLog.length > storedN) save();   // (what a pagehide left pending goes into the store now)
    myEpoch = entries.length ? entries[0].cmd.e ?? 0 : 0; lastRestartAt = typeof saved.restartedAt === 'number' ? saved.restartedAt : null;
    sharedCount = countShared(entries);
    // Reproduce the village at its last saved tick. Wall-clock time is never owed to the simulation.
    const prog = (f: number) => ui.progress(60 + Math.round(f * 8), `Gathering your villagers… ${Math.round(f * 100)}%`);
    // a checkpoint of the world (if it belongs to this very history) saves replaying most of it
    let from = 0; const cp = await loadCheckpoint(checkpointKey());
    const restored = cp && cp.meta.tick <= saved.tick ? resumeFromCheckpoint(cp, { rules: myRules, v: SYNC_PROTOCOL, site: mySite, epoch: myEpoch }, entries.map(e => ({ cmd: e.signed.cmd, tick: e.cmd.tick })), world_restore) : null;
    if (restored && cp) { w.free(); w = restored; from = cp.meta.cmds; console.info(`Resumed from a checkpoint at tick ${cp.meta.tick} (${from} of ${entries.length} commands already in it).`); }
    else if (cp) { console.info('The saved checkpoint does not belong to this history or is damaged: replaying the whole history.'); void deleteCheckpoint(checkpointKey()); }
    const rep = await replayInSlices(w, entries.slice(from).map(e => e.cmd), applyCmd, saved.tick, { onProgress: prog });
    const slow = Object.entries(rep.timing.byOp).sort((p, q) => q[1].ms - p[1].ms).slice(0, 4).map(([op, v]) => `${op} ×${v.n}: ${Math.round(v.ms)} ms`).join(', ');
    console.info(`Replayed your history: ${rep.timing.commands} commands and ${rep.timing.ticks} ticks in ${Math.round(rep.timing.totalMs)} ms (ticks alone ${Math.round(rep.timing.stepMs)} ms; slowest commands: ${slow || 'none'}).`);
  }
  lv = new Village(w, 'me', myName, true, shared, 0x2f5fa8); lv.foeColor = foeColorOf; villagesChanged();
  restoreArmyOrders(loggedTargets, sanitizeOrders(saved?.orders));
  if (saved?.paused === true) speed = 0;
  watch.mode = saved?.steward === 'steward' ? 'steward' : 'pause';
  if (!w.estate_active()) {
    w.set_reserves(0, 0);
    await commit({ op: 'reserve', x: 0, y: 0 });
  }
  lv.onReport = onLocalReport;
  Village.onBossFx = (k, x, z) => { if (Math.hypot(x - rig.target.x, z - rig.target.z) < 200) { if (k === 3) sound.warhorn(); else sound.slam(); } };   // a horn or a slam near the camera is heard
  deposits = new Deposits(w.deposits_flat(), terrain); scene.add(deposits.group); deposits.refit();
  camps = new Camps(terrain); scene.add(freeze(camps.group)); camps.sync(w.neutrals_flat());
  buildDepositLabels();
  refreshTerrain(w); lv.syncFull(); lv.markCaughtUp();
  const ev = w.take_events();
  for (let i = 0; i < ev.length; i += 4) { const e = EVENT_TEXT(ev[i], ev[i + 1], ev[i + 2]); ui.log(e.text, e.tone, ev[i + 3]); }
  rebuildForest(); updateHud();
  rig.focus(o.x, o.z, 75); rig.snap();
  await warmUp();
  PART_NAMES = state_hash_part_names().split(','); LEDGER_EXTRAS = ledger_extra_names().split(',');
  try { myRules = rules_fingerprint(seedBig); ui.setRules(myRules); } catch { /* without a fingerprint other players cannot tell our build */ }
  if (saved && (saved.v !== SYNC_PROTOCOL || saved.rules !== myRules)) console.info('This village was saved by an older build. Its history was restored before applying the current ration rules.');
  ui.setTab('build');
  addEventListener('resize', () => { if (keepSizeForKeyboard()) return; const s = renderer.getSize(tmpSize); if (s.x !== viewW() || s.y !== viewH()) renderer.setSize(viewW(), viewH()); });   // (not for the on-screen keyboard, nor for a size it already has: T22)
  bindInput();
  watch.openSave(performance.now(), saved ? openedAt - saved.savedAt : 0);
  startVillageWatch();
  if (computerVillages) await setupPve();
  if (!pveMode) connect();
  startUpdateWatch();
  setupPerf(); applySettings(settings()); onSettings((s, changed) => {
    if (changed.includes('allRealmFeatures')) { ui.setFeudalDiplomacy(realmOpen('homage')); updateSelection(); }
    if (changed.some(key => key !== 'allRealmFeatures')) applySettings(s);
  });
  const agentPort = Number(params.get('agent') ?? ''), agentToken = params.get('token') ?? '';
  if (Number.isInteger(agentPort) && agentPort >= 1024 && agentPort <= 65535 && /^[A-Za-z0-9_-]{8,128}$/.test(agentToken)) startAgentBridge({
    world: () => lv.world, commit: c => commit(c as Omit<Cmd, 'tick' | 'n'>), afterChange: () => { playerPresent(); afterLocalChange(); },
    toast: (m, k) => ui.toast(m, k ?? 'info'),
    rivals: () => [...rivals.entries()].map(([key, r]) => ({ key, name: r.name, x: r.village.ox, z: r.village.oz, online: r.online })),
    attack: (key, u) => { const r = rivals.get(key); if (!r || !r.online) return false; doAttack(key, u); return true; },
    relations: () => {
      const f = Array.from(lv.world.relations_flat()), rel = new Map<number, number[]>(); for (let i = 0; i + 3 < f.length; i += 4) rel.set(f[i], [f[i + 1], f[i + 2], f[i + 3]]);
      return [...rivals.entries()].map(([key, r]) => { const [, m, bits] = rel.get(tagOf(key)) ?? [0, 0, 0], s = standing(r); return { key, name: r.name, relation: s.rel, married: m === 1, trade: (bits & 1) !== 0, peace: (bits & 2) !== 0, alliance: (bits & 4) !== 0, honour: s.honour, my_honour: lv.world.honour(), why: s.why, war_lawful: s.lawful }; });
    },
    diplomacy: (key, action, res, amount) => doTrade(key, action, res, amount, 0),
    crownSiege: () => crownSiegeInfo(),
    attackCrown: id => { if (!detUnits(id) || !royal || lv.world.battle_active()) return false; void marchOnCrown([id], false); return true; },
    manorTowns: () => { const f = lv.world.manor_towns_flat(), j = lv.world.journeys_flat(), out: { key: string; name: string; held: number; bailiff_riding: boolean }[] = [];
      for (let i = 0; i + 2 < f.length; i += 3) { const r = [...rivals.values()].find(x => tagOf(x.key) === f[i]); let riding = false; for (let k = 0; k + 6 < j.length; k += 7) if (j[k] === JK.RECLAIM && j[k + 1] === f[i]) riding = true; if (r && f[i + 1] > f[i + 2]) out.push({ key: r.key, name: r.name, held: f[i + 1] - f[i + 2], bailiff_riding: riding }); }
      return out; },
    manorReclaims: () => pendingReclaims.map(p => ({ key: p.from, name: p.name, demands: p.n })),
    manorAct: a => onAct(a),
    realmOpen: chapter => realmOpen(chapter),
    feudal: (key, kind, arg) => { const r = rivals.get(key); return !!r && sendFeudal(r, kind, arg); },
    tagOf: key => tagOf(key),
  }, agentPort, agentToken);
  setInterval(() => { save(); updatePeers(); checkpoint(); saveRoyal(); }, 8000);
  ui.setFeudalDiplomacy(realmOpen('homage'));
  tutorial.begin(!saved); lastRealmGuideDay = realmDay(Number(lv.world.tick())); updateGoals();
  // While the guide is up it is the one voice on screen: the opening hint says what its first steps say, and the computer villages' introduction goes into the
  // chronicle instead of a toast. On a small phone the guide, the hint and that toast together hid the whole village (audit 2026-12-09 G4).
  if (!tutorial.isActive) { ui.hint('Choose a building on the right, then click the ground. Start with houses and a farm.'); setTimeout(() => ui.hint(null), 7000); }
  if (pveIntro) { if (tutorial.isActive) ui.log(pveIntro, 'info', Number(lv.world.tick())); else ui.toast(pveIntro, 'info'); pveIntro = ''; }
  // A Home Screen app on iPhone and iPad keeps its own storage, apart from Safari's: a player who started in Safari finds an empty village here at first.
  if (!saved && isInstalledApp()) ui.toast('Playing from the Home Screen keeps its own save. To bring a village over from the browser, save a backup there and restore it here (Settings → Data & network).', 'info');
  if (hasSavedFlag() || !lv.world.style()) applyFlag(loadFlag());
  ui.enterGame();                       // everything is ready: reveal the game
  initMobileUi(); initStack(); initBackNav(standardLayers(ui));   // (back gesture closes what is open: touch audit T7)
  if (watch.review && !document.hidden) ui.openSteward();
  renderWatch();
  battleBanner();
  if (DEBUG_HOOKS) (window as unknown as { __dbg: unknown }).__dbg = { get lv() { return lv; }, rig, get terrain() { return terrain; }, view: (x: number, z: number, dist: number, yaw: number, pitch: number) => { const g = (rig as unknown as { goal: Record<string, number> }).goal; Object.assign(g, { x, z, dist, yaw, pitch }); rig.snap(); }, cheat: (a: number, x: number, y: number) => (a === 100 ? runModelVillage(false) : doCheat(a, x, y)), select: (i: number | null) => selectBuilding(i), kind: (k: number | null) => selectKind(k), after: () => afterLocalChange(), get tunnels() { return tunnels; }, get renderer() { return renderer; }, get scene() { return scene; }, get perf() { return perf; }, audit: auditModel, get royal() { return royal; }, get travellers() { return travellers; }, crownGoIn: (id: number) => crownGoIn(id), crownMarch: (ids: number[]) => marchOnCrown(ids, false), crownCard: () => crownWarHtml() };
  last = performance.now(); startBackgroundClock(); requestAnimationFrame(frame);
  setTimeout(() => { void setupRoyal().catch(e => console.warn('The royal city could not be built:', e)); }, 1200);   // (after the first frames: the March is far from every village)
}

/** Compile every shader and draw a few real frames (shadow map, textures, trees) behind the loading screen,
 *  so nothing pops in or stalls once the player sees the world. */
async function warmUp() {
  ui.progress(72, 'Compiling shaders…'); await nextFrame();
  fx.warm(true); effects.warm(true);
  // both versions of every shader: with the lamps and fire light (night, fires) and without them (day); see lightLamps()
  const specks = warmBuildingMaterials(); specks.position.copy(rig.target); scene.add(specks);   // (and the building materials not yet on the map)
  try { setPointLights(true); await renderer.compileAsync(scene, rig.cam); setPointLights(false); await renderer.compileAsync(scene, rig.cam); } catch { /* older drivers: the warm-up frames below compile instead */ }
  scene.remove(specks);
  fx.warm(false); effects.warm(false);
  ui.progress(86, 'Baking shadows…'); await nextFrame();
  const view = Math.max(90, rig.dist * 1.7 + 50);
  for (let i = 0; i < 4; i++) {
    rig.update(0.016); rig.cam.updateMatrixWorld(true); atmo.follow(rig.target); forest.setLight(atmo.lightDirection, atmo.sun, atmo.hemi); forest.tick(0, rig.cam.position, rig.target, settings().shadows ? 135 : 0, rig.cam);
    crowd.begin(); lv.draw(crowd, rig.target.x, rig.target.z, view, rig.cam.position, Infinity); crowd.end();
    renderer.shadowMap.needsUpdate = true; drawScene();   // the first frames compile and fill the shadow map (and the image effects' shaders)
    (renderer.getContext() as WebGL2RenderingContext).finish();
    ui.progress(86 + i * 3, i < 3 ? 'Baking shadows…' : 'Almost ready…'); await nextFrame();
  }
  ui.progress(100, 'Welcome.'); await nextFrame();
}

// ---------- scene sync ----------
let forestDirtyFlag = false;
function rebuildForest(later = false) {
  const all = [lv, ...[...rivals.values()].map(r => r.village)];
  const rocks: { x: number; z: number; r: number }[] = []; { const d = lv.world.deposits_flat(); for (let i = 0; i + 4 < d.length; i += 5) if (d[i + 4] > 0) rocks.push({ x: d[i + 1], z: d[i + 2], r: 5 }); }   // trees do not grow through ore and rock
  { const n = lv.world.neutrals_flat(); for (let i = 0; i + 3 < n.length; i += 4) rocks.push({ x: n[i + 1], z: n[i + 2], r: PLACE_RADIUS[n[i]] + 2 }); }   // nor through the abbeys, ruins and camps you have found
  const clear = [...all.flatMap(v => v.clear), ...rocks], lines = all.flatMap(v => v.clearLines), keep = all.flatMap(v => v.keep);
  if (later) forest.rebuildLater(clear, lines, keep); else forest.rebuild(clear, lines, keep);
  // grass keeps off buildings, roads, rocks and camps, but not ground cleared of trees by felling (that is meadow) nor burnt ground (it is not green: see grasstufts.ts)
  grass?.setMasks([...all.flatMap(v => v.clearBase), ...rocks], lines);
  forestDirtyFlag = false;
}

function allScorch() {
  const parts = [lv, ...[...rivals.values()].map(r => r.village)].map(v => v.world.scorch_flat()), n = parts.reduce((a, p) => a + p.length, 0), out = new Float32Array(n);
  let o = 0; for (const p of parts) { out.set(p, o); o += p.length; } return out;
}

// Remote terrain edits are refreshed in local tiles. Remember old tiles so demolition also restores the ground.
const remoteTerrainTiles = new WeakMap<World, Set<string>>();
const REMOTE_TILE = 32;

/** Re-level the ground of a whole village: pads, graded paths, craters and burn scars. */
/** How far from the hall the ground is read: the village's border, and the levelled ground of an embassy that stands near it, which reaches far past it. */
function terrainReach(w: World): number {
  const ox = w.origin_x(), oz = w.origin_y(), f = w.buildings_flat(); let reach = w.build_radius() + 12;
  for (let i = 0; i + 9 < f.length; i += 10) if (f[i] === 49) reach = Math.max(reach, Math.hypot(f[i + 2] - ox, f[i + 3] - oz) + (radii[49] ?? 24) * 1.15 + 5);
  return reach;
}
/** Painted ground (paint.rs): your village's strokes go into the shader's map, every village's tint the ground where the map does not reach. */
function syncPaint() {
  if (!lv) return;
  const parts = [lv, ...[...rivals.values()].map(r => r.village)].map(v => v.world.paints_flat()), n = parts.reduce((a, p) => a + p.length, 0), all = new Float32Array(n);
  let o = 0; for (const p of parts) { all.set(p, o); o += p.length; }
  const box = terrain.setPaints(all, parts[0], lv.ox, lv.oz);
  if (box) terrain.recolour(box[0], box[1], box[2], box[3]);
  grass?.invalidate();
}
function refreshTerrain(w: World, box: [number, number, number, number] | null = null) {
  atmo.invalidateShadows();
  terrain.scorch = allScorch();
  syncPaint();
  if (royal && w === royal.world) {   // (the whole city and its bridge-head: far from every village)
    terrain.refreshBox(w, ROYAL_BOX[0], ROYAL_BOX[1], ROYAL_BOX[2], ROYAL_BOX[3], 2300, 0);
    // the walls across the land bridge stand west of that box: the ground round each of them, in tiles
    const b = w.buildings_flat(), tiles = new Set<string>();
    for (let i = 0; i + 9 < b.length; i += 10) if (b[i + 2] < ROYAL_BOX[0]) tiles.add(Math.floor(b[i + 2] / REMOTE_TILE) + ',' + Math.floor(b[i + 3] / REMOTE_TILE));
    for (const key of tiles) { const [ix, iz] = key.split(',').map(Number); terrain.refreshBox(w, ix * REMOTE_TILE - 8, iz * REMOTE_TILE - 8, (ix + 1) * REMOTE_TILE + 8, (iz + 1) * REMOTE_TILE + 8, 2300, 0); }
    return;
  }
  const ox = w.origin_x(), oz = w.origin_y();
  const others = [...rivals.values()].map(r => ({ x: r.village.ox, z: r.village.oz })).concat(lv ? [{ x: lv.ox, z: lv.oz }] : []).filter(p => Math.hypot(p.x - ox, p.z - oz) > 1);
  if (box) terrain.refreshBox(w, box[0], box[1], box[2], box[3], ox, oz, others);
  else terrain.refresh(w, ox, oz, terrainReach(w), others);
  const city = w.build_radius() + 12, old = remoteTerrainTiles.get(w), remote = new Set<string>();
  const buildings = w.buildings_flat();
  for (let i = 0; i + 9 < buildings.length; i += 10) {
    const kind = buildings[i], x = buildings[i + 2], z = buildings[i + 3];
    if (kind !== 23 && kind !== 24 && kind !== 35 && kind !== 37 && kind !== 38) continue;
    const reach = kind === 38 ? 38 : kind === 23 ? 25 : 16;
    if (Math.max(Math.abs(x - ox), Math.abs(z - oz)) + reach <= city) continue;
    for (let ix = Math.floor((x - reach) / REMOTE_TILE); ix <= Math.floor((x + reach) / REMOTE_TILE); ix++) {
      for (let iz = Math.floor((z - reach) / REMOTE_TILE); iz <= Math.floor((z + reach) / REMOTE_TILE); iz++) remote.add(ix + ',' + iz);
    }
  }
  for (const key of new Set([...remote, ...(old ?? [])])) {
    const [ix, iz] = key.split(',').map(Number), x = ix * REMOTE_TILE, z = iz * REMOTE_TILE;
    terrain.refreshBox(w, x, z, x + REMOTE_TILE, z + REMOTE_TILE, ox, oz, others);
  }
  remoteTerrainTiles.set(w, remote);
  deposits?.refit();
}
/** The ground that changes when this building is put up or upgraded: the building and its levelled pad, and the paths that run to it. (Everything else is brought up to date a moment later: see `settleTerrain`.) */
function focusBox(idx: number): [number, number, number, number] | null {
  const w = lv.world, f = w.buildings_flat(), o = idx * 10; if (idx < 0 || o + 3 >= f.length) return null;
  const kind = f[o]; if (kind === 24 || kind === 32 || kind === 33 || kind === 34 || kind === 2 || kind === 21 || kind === 22) return null;   // earthworks and walls reshape more ground than that
  const r = (shared.radii[kind] ?? 4) * 1.4 + 10; let x0 = f[o + 2] - r, x1 = f[o + 2] + r, z0 = f[o + 3] - r, z1 = f[o + 3] + r;
  const rd = w.roads_flat();
  for (let i = 0; i + 5 < rd.length; i += 6) if (rd[i + 4] === idx || rd[i + 5] === idx) { x0 = Math.min(x0, rd[i] - 7, rd[i + 2] - 7); x1 = Math.max(x1, rd[i] + 7, rd[i + 2] + 7); z0 = Math.min(z0, rd[i + 1] - 7, rd[i + 3] - 7); z1 = Math.max(z1, rd[i + 1] + 7, rd[i + 3] + 7); }
  return [x0, z0, x1, z1];
}
/** After a local refresh, the rest of the village's ground is re-read in a few slices over the next moments (in case a path elsewhere was re-routed), not all in one frame. */
let settleTimer: number | undefined;
function settleTerrain() {
  clearTimeout(settleTimer);
  settleTimer = window.setTimeout(() => {
    const w = lv.world, R = terrainReach(w), ox = w.origin_x(), oz = w.origin_y();
    for (let k = 0; k < 4; k++) window.setTimeout(() => { if (lv.world === w) refreshTerrain(w, [ox - R, oz - R + (2 * R * k) / 4, ox + R, oz - R + (2 * R * (k + 1)) / 4]); }, 70 * k);
  }, 1500);
}
function refreshAll() { refreshTerrain(lv.world); for (const r of rivals.values()) refreshTerrain(r.village.world); lv.syncFull(); for (const r of rivals.values()) r.village.syncFull(); }

function showVillageFlag() {
  const canvas = document.querySelector<HTMLCanvasElement>('#village-flag'); if (!canvas) return;
  const flag = unpackFlag(lv.world.style()) ?? loadFlag(), style = String(packFlag(flag));
  if (canvas.dataset.style === style) return;
  paintFlag(canvas, flag); canvas.dataset.style = style;
}
/** Fly this flag from now on: part of the village's state, so everyone sees it. */
function applyFlag(f: Flag) {
  const n = packFlag(f); if (lv.world.style() === n) return;
  if (lv.world.set_style(n)) { commit({ op: 'style', kind: n }); lv.syncFull(); }
}

function afterLocalChange(focus?: number) {
  const box = focus !== undefined ? focusBox(focus) : null;
  refreshTerrain(lv.world, box); if (box) settleTerrain(); lv.syncFull(); deposits?.attach(lv.world.buildings_flat()); lv.afterTick(); if (forestDirtyFlag) rebuildForest(true); updateSelection(); updateHud(); }

/** How we stand with another village: feeling, marriage and treaties (1 trade pact, 2 peace, 4 alliance). */
/** Armies may march only on a village we are at war with: declaring war drops the feeling to -80 or lower and ends every treaty. */
const WAR_BELOW = -60;
function atWarWith(key: string) { return !lv.world.feudal_peace(tagOf(key)) && relOf(key).rel <= WAR_BELOW; }
/** An alliance is in force with this village (treaty bit 4): allies cannot attack each other, and can send soldiers to help (docs/ALLIES.md). */
function isAlly(key: string) {
  return (relOf(key).treaties & 4) !== 0 || feudalBond(lv.world, tagOf(key)) !== undefined;
}
/** Field armies that are guests of an ally (not ours to order). */
function guestIds(): Set<number> { const f = lv.world.det_flat(), al = lv.world.det_ally_flat(), out = new Set<number>(); for (let i = 0; i < al.length; i++) if (al[i] !== 0) out.add(f[i * 17]); return out; }
const NOT_AT_WAR = (name: string) => `You are not at war with ${name}. Declare war on them in the Embassy first.`;
/** Opinion, honour and defiance (the core's feudal.rs): the herald of defiance's journey kind, the news of a war without defiance made on somebody else, what such a war costs. */
const JK_DEFY = JK.DEFY, HEAR_TREACHERY = 8, HONOUR_WAR_COST = 25;
/** The reasons of World.opinion_flat, in the core's order (OP_*), as the player reads them. */
const OPINION_NAMES = ['Old feelings and other dealings', 'Gifts and envoys', 'Honest trade', 'Married into your house', 'Attacked you', 'Defied you', 'You defied them', 'Made war on you without defiance', 'Made war on others without defiance', 'At war', 'Their honour'];
OPINION_NAMES[11] = 'Fealty';
OPINION_NAMES[24] = 'Kin';
OPINION_NAMES[25] = 'Failed to protect you';
OPINION_NAMES[26] = 'Seized your fief';
OPINION_NAMES[27] = 'Excommunicated';
OPINION_NAMES[28] = 'Attacked your house';
OPINION_NAMES[23] = 'You kept their runaway villeins';   // (OP_HARBOURED: set in the town that kept them)
/** How a village and ours stand, as our village sees it: the relation with what their honour adds (read off our copy of their village), why, and whether a war on them now would be lawful. */
function standing(r: Rival) {
  const tag = tagOf(r.key), w = lv.world, honour = r.village.world.honour(), f = w.opinion_flat(tag), why: { reason: string; value: number; days: number }[] = [];
  for (let i = 0; i + 2 < f.length; i += 3) why.push({ reason: OPINION_NAMES[f[i]] ?? 'Other dealings', value: f[i + 1], days: f[i + 2] });
  const h = honour_opinion(honour); if (h) why.push({ reason: OPINION_NAMES[10], value: h, days: 0 });
  return { rel: w.relation_with_honour(tag, honour), honour, myHonour: w.honour(), why, lawful: w.war_lawful_now(tag) };
}
/** What we are told when another village's defiance or declaration of war reaches us. */
const heardText = (kind: number, name: string, lawful: boolean) => kind === JK_DEFY ? `${name} has defied you: your treaties and marriage with them are ended. War may follow.`
  : lawful ? `${name} has declared war on you, after defying you.` : `${name} has declared war on you without defiance! Everyone will hear of their treachery.`;
function relOf(key: string) {
  const tag = tagOf(key), f = lv.world.relations_flat();
  for (let i = 0; i + 3 < f.length; i += 4) if (f[i] === tag) return { rel: f[i + 1], married: f[i + 2] === 1, treaties: f[i + 3] };
  return { rel: 0, married: false, treaties: 0 };
}

let raidersBrokenSeen = false;
/** Victory: every bandit camp and lair of the world has been cleared. The game carries on (raids still come by sea and land): this only says so once. */
let brokenCheck = 0;
function checkRaidersBroken() {
  if (brokenCheck++ % 120 !== 0) return;
  const broken = lv.world.raiders_broken();
  if (broken && !raidersBrokenSeen) { const t = 'Every bandit camp and lair is cleared: the raiders are broken. You have won — but raiders still come, and the village carries on.'; ui.toast(t, 'good'); ui.log(t, 'good', Number(lv.world.tick())); }
  raidersBrokenSeen = broken;
}
function updateHud() {
  checkRaidersBroken();
  const w = lv.world;
  const obligations = document.getElementById('feudal-obligations');
  if (obligations) {
    const due = records(w.homage_inbox(), 4).filter(([, kind]) => kind === 5 || kind === 8 || kind === 9).length;
    obligations.hidden = due === 0;
    obligations.textContent = due === 1 ? '1 feudal obligation' : `${due} feudal obligations`;
  }
  let barracks = -1, library = -1; const f = w.buildings_flat(); for (let i = 0; i < f.length; i += 10) { if (f[i] === 19) barracks = Math.max(barracks, f[i + 1]); else if (f[i] === LIBRARY_KIND) library = Math.max(library, f[i + 1]); }
  const flow = parseLedger(w.ledger_flat(), LEDGER_EXTRAS); for (let i = 0; i < rates.length; i++) rates[i] = steadyRate(flow, i);
  const workRows = ui.workOpen ? parseRows(w.staffing_flat(), f) : undefined;
  const workProblems = workRows?.filter(r => r.want === 0 || r.staff === 0 || [1, 2, 3, 7, 8].includes(r.status))
    .map(r => [r.idx, productionProblemsHtml(r.idx)]);
  const kinds = new Array(defs.length).fill(0); for (let i = 0; i < f.length; i += 10) kinds[f[i]]++;
  showPopulationInfo(w); showVillageFlag();
  showChoice(w, doDecide);
  ui.update({
    tick: Number(w.tick()), stocks: Array.from(w.stocks()), rates, flow, kinds, food: Array.from(World.food_table()), foodReserveDays: w.food_reserve_days(), pop: w.population(), cap: w.capacity(), sick: w.sick(),
    reserves: Array.from(w.reserves()), canSetReserves: replay?.target !== lv,
    joy: w.happiness(), eff: w.efficiency(), jobs: w.jobs(), radius: w.build_radius(), buildings: w.building_count(), storage: w.storage(),
    army: Array.from(w.army()), vets: Array.from(w.army_veterans()), queued: Array.from(w.queued()), away: Array.from(w.away()), guards: w.guards(), barracks, library, wildlife: wildlife.count,
    militaryTech: w.military_tech(), bridgeShortcuts: w.army_bridge_shortcuts(),
    vitals: Array.from(w.vitals()), beds: w.hospital_beds(), devotion: w.devotion(), winter: Array.from(w.winter_numbers()),
    work: workRows ? { rows: workRows, totals: parseTotals(w.staffing_totals()), problems: Object.fromEntries(workProblems ?? []) } : undefined,
  });
  ui.maxAttack(Array.from(w.army())); updateDets();
  { // the border follows what has been built; redrawn only when the land changed
    const key = `${w.building_count()}:${w.build_radius()}:${w.terrain_version()}`;
    if (key !== borderKey) {
      borderKey = key; const segs = territoryOutline(w.territory_flat()), pos = new Float32Array((segs.length / 2) * 3);
      for (let i = 0; i < segs.length; i += 2) { pos[(i / 2) * 3] = segs[i]; pos[(i / 2) * 3 + 1] = terrain.heightAt(segs[i], segs[i + 1]) + 0.5; pos[(i / 2) * 3 + 2] = segs[i + 1]; }
      borderRing.geometry.dispose(); const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(pos, 3)); borderRing.geometry = g;
    }
  }
}

function setReserves(grain: number, wood: number): boolean {
  if (replay?.target === lv || !Number.isInteger(grain) || !Number.isInteger(wood)) return false;
  const w = lv.world, current = w.reserves();
  if (current[0] === grain && current[1] === wood) return true;
  if (!w.set_reserves(grain, wood)) return false;
  void commit({ op: 'reserve', x: grain, y: wood });
  updateHud();
  ui.toast('Stock reserves saved.', 'good');
  return true;
}

let followedVillager: number | null = null;
function followVillager(id: number | null): boolean {
  if (id === null) { rig.stopFollowing(); return true; }
  const w = lv.world, person = lv.people.villager(id);
  if (!person || lv.people.hidden) return false;
  const started = rig.follow(() => lv.world === w && !lv.people.hidden ? lv.people.villager(id) ?? null : null, () => {
    followedVillager = null;
    ui.setFollowing(null);
  });
  if (started) {
    followedVillager = id;
    ui.setFollowing(person.name);
  }
  return started;
}

/** Was a fight going on in each village at the last look (to notice the start of one). */
const fightSeen = new Map<string, boolean>();
const raidWarningSeen = new Map<string, boolean>();

interface BattleOrder { village: Village; peer: string | null; group: number; mode: number }
let pendingBattleOrder: BattleOrder | null = null;
let raidWagon: { x: number; z: number; yaw: number } | null = null;
let visibleBattlePins: { pin: BattlePin; el: HTMLElement }[] = [];

function setBattlefield(orders: BattlePin[], objective: RaidObjective | null, angle = 0) {
  raidWagon = objective?.kind === 'caravan' && !objective.lost ? { x: objective.x, z: objective.z, yaw: -angle - Math.PI / 2 } : null;
  const points = objective && !objective.lost
    ? [...orders, { x: objective.x, z: objective.z, text: objectiveName(objective), objective: true }] : orders;
  while (visibleBattlePins.length > points.length) visibleBattlePins.pop()!.el.remove();
  points.forEach((pin, i) => {
    let entry = visibleBattlePins[i];
    if (!entry) {
      const el = document.createElement('div');
      el.className = 'lbl battle-pin';
      ui.labels.append(el);
      entry = visibleBattlePins[i] = { pin, el };
    }
    entry.pin = pin;
    entry.el.classList.toggle('objective', !!pin.objective);
    if (entry.el.textContent !== pin.text) entry.el.textContent = pin.text;
  });
}

function drawBattlefieldPins() {
  for (const { pin, el } of visibleBattlePins) {
    const y = terrain.walkAt(pin.x, pin.z) + (pin.objective ? 5.8 : 0.85);
    vtmp.set(pin.x, y, pin.z).project(rig.cam);
    const visible = !showroom && vtmp.z >= -1 && vtmp.z <= 1 && Math.abs(vtmp.x) < 1 && Math.abs(vtmp.y) < 1;
    el.hidden = !visible;
    if (visible) el.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px,${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%,-100%)`;
  }
}

function setPendingBattleOrder(order: BattleOrder | null) {
  pendingBattleOrder = order;
  ui.setBattleTarget(order?.mode ?? null);
}

function chooseBattleOrder(village: Village, peer: string | null, group: number, mode: number) {
  if (replay?.target === village) return;
  const order = { village, peer, group, mode };
  if (mode === 0 || mode >= FIRST_STANCE) { setPendingBattleOrder(null); sendBattleOrder(order, 0, 0); return; }
  if (selectedKind !== null) selectKind(null);
  cancelMarchPreview();
  showRoute();
  ui.hint(null);
  ui.tip(null);
  setPendingBattleOrder(order);
}

/** The battle whose companies we may order: our own village's, else the one our army attacks (not while watching a replay of it). */
function coBattle(): CoBattle | null {
  if (lv.world.battle_active() && replay?.target !== lv) return { world: lv.world, tag: 0, side: 0, peer: null };
  for (const r of rivals.values()) if (r.village.world.battle_active() && r.village.world.battle_tag() === myTag() && replay?.target !== r.village) return { world: r.village.world, tag: myTag(), side: 1, peer: r.key };
  return null;
}

/** Orders for companies, sent like the troop groups' orders (see `sendBattleOrder`): to the defender when we attack and they are online, else applied to our copy (and, in our own
 *  village, signed into our history). */
function sendCoOrders(b: CoBattle, orders: CoOrder[]) {
  const r = b.peer === null ? null : rivals.get(b.peer);
  if (b.peer !== null && !r) return false;
  let any = false;
  for (const o of orders) {
    const files = Math.max(0, Math.min(30, Math.round(o.files))), command = { op: 'coorder' as const, idx: o.id, kind: o.mode, x: o.x, y: o.z, angle: o.angle, rot: files | (o.flags << 8) };
    if (r?.online) { void commit({ ...command, to: r.key }); any = true; }
    else if (b.world.co_order(b.tag, o.id, o.mode, o.x, o.z, o.angle, files, o.flags)) { any = true; if (b.peer === null) void commit(command); }
  }
  if (any) { battleBanner(); if (orders.some(o => o.mode >= 1 && o.mode <= 3)) { const n = orders.length; fx.burst(orders.reduce((s, o) => s + o.x, 0) / n, orders.reduce((s, o) => s + o.z, 0) / n, false); } }
  return any;
}

function sendBattleOrder(order: BattleOrder, x: number, y: number) {
  const { village, peer, group, mode } = order;
  if (!village.world.battle_active() || replay?.target === village) return false;
  const r = peer === null ? null : rivals.get(peer);
  const command = { op: 'battleorder' as const, idx: group, kind: mode, x, y };
  if (peer !== null && !r) return false;
  if (r?.online) void commit({ ...command, to: r.key });
  else {
    if (!village.world.battle_order(r ? myTag() : 0, group, mode, x, y)) return false;
    if (peer === null) void commit(command);
    battleBanner();
  }
  if (mode !== 0 && mode < FIRST_STANCE) fx.burst(x, y, false);
  ui.toast(mode === 0 ? 'Order cleared.' : 'Battle order issued.', 'info');
  return true;
}

/** The red banner while a fight is on, for the first village with one: who attacks from where, which side you are on, a click to look at the attackers, and what you can do about it. The same
 *  options exist for both sides (see defence.ts). A raid on your own village also takes the camera there at once when "Jump to raiders" is on. */
/** The army view over a battle (key K, or the Command screen button): made when first wanted. */
let cmdScreen: CommandScreen | null = null;
const commandScreen = () => cmdScreen ??= new CommandScreen(k => unitIcon(k, 16), toggleBattleView);
let battleViewAvailable = false;
function toggleBattleView() {
  const opening = !cmdScreen?.active;
  if (opening && !battleViewAvailable) return;
  if (pendingBattleOrder) setPendingBattleOrder(null);
  if (opening && (selectedKind !== null || zoneIdx !== null || rallyPick !== null)) selectKind(null);
  commandScreen().set(opening);
  ui.minimizeBattle(!opening);
  battleBanner();
  if (!opening) document.querySelector<HTMLButtonElement>('#battle-acts [data-label="Battle view"]')?.focus();
}

/** The objective's line in the battle panel: what to do, how long, and plainly whether it is going well (kept, being taken, lost). */
function raidGoalLine(o: RaidObjective, deployment: number): string {
  const caravan = o.kind === 'caravan', pct = Math.round(o.capture * 100);
  const time = `${arrivalTime(o.left, TICK_RATE)} ${deployment > 0 ? 'after deployment' : 'left'}`;
  const [cls, text] = o.lost
    ? ['lost', caravan ? 'Caravan lost: the raiders took the wagon. Drive them off to save the village.' : 'Gate lost. Drive off the raiders.']
    : !caravan ? ['', `${objectiveName(o)} · ${time}`]
    : o.capture > 0 ? ['danger', `Raiders are taking the wagon (${pct}%): get soldiers next to it! · ${time}`]
    : o.left > 0 ? ['', `Protect the caravan · ${time} · keep soldiers by the wagon`]
    : ['', 'The wagon leaves as soon as no raider is at it'];
  return `<small class="raid-goal ${cls}">${esc(text)}</small>`;
}

function battleBanner() {
  const list: { v: Village; who: string; mine: boolean; key: string }[] = [{ v: lv, who: 'your village', mine: true, key: 'me' }, ...[...rivals.values()].map(r => ({ v: r.village, who: r.name + "'s village", mine: false, key: r.key })), ...(royal ? [{ v: royal, who: 'the royal city', mine: false, key: 'crown' }] : [])];
  for (const { v, mine, key } of list) {   // every village is watched, including during the warning period
    const on = v.world.battle_active(), was = fightSeen.get(key) ?? false; fightSeen.set(key, on);
    const warning = v.world.raid_warning_ticks() > 0, warned = raidWarningSeen.get(key) ?? false; raidWarningSeen.set(key, warning);
    if (warning && !warned && (!mine || v.world.raid_spotted())) {
      const dir = compassWord(Math.cos(v.world.raid_warning_angle()), Math.sin(v.world.raid_warning_angle()));
      const src = v.world.raid_source(), from = src.length ? ` They set out from the bandit camp ${Math.round(Math.hypot(src[0] - v.world.origin_x(), src[1] - v.world.origin_y()))} paces away: clear it and the raids come less often.` : '';
      const msg = `${mine ? 'Your watchtower sights' : 'Lookouts sight'} bandits gathering to attack ${mine ? 'your village' : (rivals.get(key)?.name ?? 'a village') + "'s village"} from the ${dir}.${mine ? from : ''}`;
      ui.toast(msg, 'bad'); ui.log(msg, 'bad', Number(v.world.tick()));
      if (mine && replay?.target !== v) {
        sound.warhorn();
        if (settings().pauseForRaids && speed > 0 && !watch.away && !document.hidden) setSpeed(0);
      }
    }
    if (shouldAutoJump(was, on, settings().jumpToRaiders, roleOf(mine, v.world.battle_tag(), myTag()))) lookAtAttackers(v);
    if (on && !was) announceBoss(v, mine, key);
  }
  const controllable = list.find(({ v, mine }) => v.world.battle_active() && (mine || v.world.battle_tag() === myTag()));
  battleViewAvailable = !!controllable;
  if (!battleViewAvailable) cmdScreen?.set(false);
  if (pendingBattleOrder && (pendingBattleOrder.village !== controllable?.v || replay?.target === pendingBattleOrder.village)) setPendingBattleOrder(null);
  for (const { v, who, mine, key } of controllable ? [controllable] : list) {
    const w = v.world;
    if (!w.battle_active() && w.raid_warning_ticks() > 0 && (!mine || w.raid_spotted())) {
      const seconds = arrivalTime(w.raid_warning_ticks(), TICK_RATE);
      const dir = compassWord(Math.cos(w.raid_warning_angle()), Math.sin(w.raid_warning_angle()));
      const bossWarning = w.raid_warning_boss() ? ' A warlord leads them.' : '';
      const objective = parseRaidObjective(w.raid_objective());
      const text = `Raid approaching from the ${dir} in about ${seconds} at 1×.${bossWarning}`;
      const f = foeFocus(w.raid_warning_angle(), v.ox, v.oz, w.build_radius(), w.raid_distance(w.raid_warning_angle()));
      setBattlefield([], objective, w.raid_warning_angle());
      const preparing = mine && replay?.target !== v;
      const towers = preparing ? openGarrisons(w, objective ?? f) : [];
      const ready = preparing ? Math.min(w.army()[1], towers.reduce((n, tower) => n + tower.slots, 0)) : 0;
      const paused = preparing && (speed === 0 || !!watch.review);
      const briefing = objective
        ? `<small class="raid-goal">${objectiveName(objective)} · ${objective.kind === 'gate' ? 'Keep it standing until the raiders break.' : 'Keep soldiers by the wagon until it can leave: an army camped by it guards it.'} Click to locate it.</small>`
        : '<small>Muster troops and man your towers.</small>';
      ui.battle(`${icon('attack', 16, { mono: true })} Raiders approaching<small>${esc(text)}${paused ? ' Countdown paused.' : ''}</small>${briefing}`,
        () => rig.focus(objective?.x ?? f.x, objective?.z ?? f.z, 65), mine ? { greed: w.bribe_greed() } : undefined);
      const actions: Parameters<UI['battleControls']>[0] = [];
      if (preparing) {
        actions.push({ label: 'Military', icon: 'army', title: 'Check your standing army and training queue', run: () => ui.setTab('army') });
        if (ready > 0) actions.push({ label: `Man towers (${ready})`, icon: 'watchtower', title: 'Station available archers at towers and keeps nearest the raid', run: () => manRaidTowers(w, objective ?? f) });
        if (paused) actions.push({ label: 'Resume countdown', icon: 'play', title: 'Let the raid countdown continue at normal speed', run: () => { playerPresent(); setSpeed(1); battleBanner(); } });
      }
      ui.battleControls(actions);
      return;
    }
    if (!w.battle_active()) continue;
    const [d, a] = w.battle_men();   // (men, not bodies: a royal soldier stands for several, siege_crown.rs)
    const crownFight = key === 'crown', rs = crownFight ? w.royal_status() : null;
    const ang = w.battle_angle(), tag = w.battle_tag(), dir = compassWord(Math.cos(ang), Math.sin(ang));
    const boss = parseBoss(w.battle_boss()), lair = w.battle_lair().length > 0;
    const strip = boss ? `<span class="bossstrip" title="${esc(bosses[boss.kind - 1]?.desc ?? '')}">${icon(lair ? 'lair' : boss.kind === 1 ? 'horn' : 'boss', 16, { mono: true })} ${esc(bossLine(bosses, boss))}<i><b class="${boss.phase > 0 ? 'rage' : ''}" style="width:${Math.round(hpFraction(boss) * 100)}%"></b></i></span>` : '';
    const role = roleOf(mine, tag, myTag());
    const objective = parseRaidObjective(w.raid_objective());
    const canOrder = (mine || role === 'attack') && replay?.target !== v && !crownFight;   // (no battle orders in the royal city: the assault goes in ring by ring)
    setBattlefield(canOrder ? orderPins(w.battle_order_points(mine ? 0 : myTag())) : [], objective, ang);
    const attacker = tag === 0 ? 'Bandits' : (tag === myTag() ? 'Your army' : rivalName(tag));
    const text = lair ? `Your army fights in the lair. March it away to break off.`
      : role === 'defend' ? `${attacker} attack${tag === 0 ? '' : 's'} from the ${dir}.`
      : crownFight && rs ? `${attacker} ${tag === myTag() ? 'storms' : 'storm'} ${STAGE_NAMES[rs[0]] ?? 'the keep'} (ring ${Math.min(7, rs[0] + 1)} of 7): wave ${rs[10]}, ${rs[16 + Math.min(6, rs[0])]} more men behind the gate, ${rs[3]} in reserve.`
      : role === 'attack' ? `Your army attacks from the ${dir}. You are the attacker.` : `${attacker} attack${tag === 0 ? '' : 's'} from the ${dir}. You are watching.`;
    const armies = fieldArmiesFree(), standing = w.battle_standing().reduce((x: number, y: number) => x + y, 0);
    const acts: { label: string; title: string; run: () => void; icon?: string; disabled?: boolean }[] = [];
    if (objective && !objective.lost) acts.push({ icon: objective.kind, label: 'Find objective', title: objectiveName(objective), run: () => rig.focus(objective.x, objective.z, 55) });
    for (const act of actionsFor(role, { armies, standing, reserve: 0 })) {
      if (lair || crownFight) continue;
      if (act === 'send-armies') acts.push({ icon: 'army', label: `Send armies out (${armies})`, title: 'Your field armies march to the raiders and join the defence', run: () => { void orderArmies(freeArmyIds(), orderDefend); } });
      else if (act === 'sally') acts.push({ icon: 'attack', label: `Sally out (${standing})`, title: 'The soldiers at their posts leave them and march out to meet the raiders as a field army', run: () => doSally() });
      else if (act === 'retreat') acts.push({ icon: 'halt', label: 'Retreat', title: 'Call off the attack: your soldiers break off and run for home', run: () => doRetreat(key) });
    }
    const greed = role === 'defend' && !lair && tag === 0 ? w.bribe_greed() : undefined;
    const offer = greed !== undefined && replay?.target !== v ? bribeOffer(w.bribe_price(), w.stocks()[GOLD], greed) : undefined;
    const deployment = w.battle_deploy_remaining();
    const objectiveLine = objective ? raidGoalLine(objective, deployment) : '';
    const elapsed = (deployment > 0 ? `Forming up · ${Math.ceil(deployment)}s` : `${Math.round(w.battle_time())}s`)
      + (speed > 1 && role !== 'watch' ? ' · Normal speed during battle' : '');
    // One headline (where, the tally, the clock) and one line of what is going on: the how-to lives in the tooltip, not on the screen.
    const tally = `<span class="btally" title="${lair ? 'Your army' : 'Defenders'} ${d} · ${lair ? 'The lair' : 'Attackers'} ${a}"><b class="us">${d}</b> vs <b class="them">${a}</b> · ${elapsed}</span>`;
    ui.battle(`${icon('attack', 16, { mono: true })} ${lair ? 'Battle at the lair' : `Battle at ${who}`} ${tally}<small>${text}</small>${strip}${objectiveLine}`,
      () => lookAtAttackers(v), greed === undefined ? undefined : { greed, offer, pay: doBribe },
      `Click to look at the ${lair ? 'fight' : 'attackers'}${role === 'defend' && !lair ? '. Right-click the raiders with an army selected to send it.' : ''}`);
    if (battleViewAvailable && !cmdScreen?.active) acts.unshift({ icon: 'army', label: 'Battle view', title: 'Open the army roster and battle orders', run: toggleBattleView });
    if (cmdScreen?.active) cmdScreen.update(w.battle_roster(), role === 'attack' ? 1 : 0, { mine: role === 'attack' || lair ? 'Your army' : 'Defenders', theirs: esc(lair ? 'The lair' : role === 'attack' ? who : attacker) });
    const cb = canOrder ? coBattle() : null;
    if (cmdScreen?.active && cb) cmdScreen.companies(coCtl.rows(cb), coCtl.selected, (id, add) => {   // a company's row: select it and look at it
      coCtl.select(add && coCtl.selected.includes(id) ? coCtl.selected.filter(i => i !== id) : [id], add);
      const c = coCtl.companies(cb).find(q => q.id === id); if (c && !add) rig.focus(c.x, c.z, 55);
      battleBanner();
    });
    const order = canOrder ? (group: number, mode: number) => chooseBattleOrder(v, mine ? null : key, group, mode) : undefined;
    ui.battleControls(acts, order, order ? w.battle_orders(mine ? 0 : myTag()) : undefined);
    return;
  }
  ui.battle(null);
  ui.battleControls();
  cmdScreen?.set(false);
  setBattlefield([], null);
}

function openGarrisons(w: World, target: { x: number; z: number }) {
  const buildings = w.buildings_flat(), garrison = w.garrison_flat();
  const towers: { idx: number; slots: number; occupied: number; distance: number }[] = [];
  for (let i = 0; i < buildings.length; i += STRIDE) {
    const idx = i / STRIDE, occupied = garrison[idx], slots = w.garrison_cap(idx) - occupied;
    if (buildings[i] === WALL_KIND) continue;   // (a wall piece takes crossbowmen, who cost iron and tools: only the player posts them)
    if (slots > 0) towers.push({ idx, slots, occupied, distance: (buildings[i + 2] - target.x) ** 2 + (buildings[i + 3] - target.z) ** 2 });
  }
  return towers.sort((a, b) => a.distance - b.distance || a.idx - b.idx);
}

function manRaidTowers(w: World, target: { x: number; z: number }) {
  if (lv.world !== w || replay?.target === lv || w.raid_warning_ticks() === 0 || w.battle_active()) return;
  playerPresent();
  let available = w.army()[1], stationed = 0;
  for (const tower of openGarrisons(w, target)) {
    const add = Math.min(tower.slots, available);
    if (!add) break;
    const count = tower.occupied + add;
    if (w.garrison_set(tower.idx, count) !== 0) continue;
    void commit({ op: 'garrison', idx: tower.idx, kind: count });
    stationed += add; available -= add;
  }
  if (stationed > 0) {
    afterLocalChange();
    ui.toast(`${stationed} ${stationed === 1 ? 'archer has' : 'archers have'} taken up a post.`, 'good');
  }
  battleBanner();
}

/** A fight has just begun in this village: if a boss leads it, say so (who, from where) and, for a lair, take the camera there. */
function announceBoss(v: Village, mine: boolean, key: string) {
  const w = v.world, boss = parseBoss(w.battle_boss()); if (!boss) return;
  if (w.battle_lair().length) { const t = lairAnnouncement(bosses, boss); ui.toast(t, 'info'); ui.log(t, 'info', Number(w.tick())); if (mine) lookAtAttackers(v); return; }
  const dir = compassWord(Math.cos(w.battle_angle()), Math.sin(w.battle_angle())), who = mine ? 'your village' : (rivals.get(key)?.name ?? 'a village') + "'s village";
  const t = raidAnnouncement(bosses, boss, dir, mine, who); ui.toast(t, 'bad'); ui.log(t, 'bad', Number(w.tick())); if (mine) sound.warhorn();
}

/** The health bar that floats over the boss while he stands: follows him on the screen (a thin bar and his name). */
let bossBarEl: HTMLDivElement | null = null; let bossFill: HTMLElement | null = null;
function updateBossBar() {
  let b: ReturnType<Village['army']['bossAt']> = null;
  for (const v of allVillages()) { if (v.world.battle_active()) { b = v.army.bossAt(); if (b) break; } }
  if (!b) { if (bossBarEl) bossBarEl.hidden = true; return; }
  if (!bossBarEl) { bossBarEl = document.createElement('div'); bossBarEl.id = 'bossbar'; bossBarEl.innerHTML = '<span></span><i><b></b></i>'; document.body.appendChild(bossBarEl); }
  vtmp.set(b.x, b.y, b.z).project(rig.cam);
  const on = vtmp.z < 1 && Math.abs(vtmp.x) < 1.1 && Math.abs(vtmp.y) < 1.1;
  if (bossBarEl.hidden === on) bossBarEl.hidden = !on; if (!on) return;
  bossBarEl.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px, ${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%, -100%)`;
  const title = bossTitle(bosses, b.boss, b.name), name = bossBarEl.firstElementChild as HTMLElement; if (name.textContent !== title) name.textContent = title;
  bossFill ??= bossBarEl.querySelector('b') as HTMLElement;
  const w = Math.round(Math.max(0, Math.min(1, b.hp / b.max)) * 100) + '%'; if (bossFill.style.width !== w) bossFill.style.width = w;
  const rage = b.phase > 0; if (bossFill.classList.contains('rage') !== rage) bossFill.classList.toggle('rage', rage);
}

/** A parchment plate over each of our armies on the map (its banner's colour, its name and how many soldiers it has), the way a map labels a town; a click selects the army. The nearer
 *  plate keeps its place where two would overlap and the other is stacked above or below it; far off, the banner and the minimap say enough. In a fight the companies have their own plates (companyui.ts). */
const armyPlateEls: HTMLDivElement[] = [];
let plateHeight = 22;   // (measured off the first plate shown: with a flag it is two lines tall)
function updateArmyPlates() {
  const f = detsNow(lv.world), cam = rig.cam.position, placed: { x: number; y: number }[] = [];
  const list: { id: number; x: number; z: number; n: number; d: number }[] = [];
  if (!showroom) for (let o = 0; o + 17 <= f.length; o += 17) {
    const id = f[o], p = lv.field.position(id); if (!p || lv.field.stateOf(id) === 8) continue;
    const d = Math.hypot(p.x - cam.x, p.z - cam.z); if (d > 240) continue;
    list.push({ id, x: p.x, z: p.z, n: f[o + 3] + f[o + 4] + f[o + 5] + f[o + 6] + f[o + 7] + f[o + 16], d });
  }
  list.sort((a, b) => Number(multiDets.includes(b.id)) - Number(multiDets.includes(a.id)) || a.d - b.d);
  const color = '#' + lv.field.friend.toString(16).padStart(6, '0'), fl = unpackFlag(lv.world.style()), flag = fl ? flagImage(fl) : '';
  let n = 0;
  for (const a of list) {
    vtmp.set(a.x, terrain.walkAt(a.x, a.z) + 4.4, a.z).project(rig.cam);
    if (vtmp.z >= 1 || Math.abs(vtmp.x) > 1.05 || Math.abs(vtmp.y) > 1.05) continue;
    const sx = (vtmp.x * 0.5 + 0.5) * viewW(), sy0 = (-vtmp.y * 0.5 + 0.5) * viewH();
    // two armies side by side (one just split off, or both camped at the barracks) get their plates stacked, each clickable, instead of one hiding the other
    const h = plateHeight + 4, sy = [0, -h, h, -2 * h, 2 * h].map(dy => sy0 + dy).find(y => !placed.some(p => Math.abs(p.x - sx) < 80 && Math.abs(p.y - y) < h));
    if (sy === undefined) continue;
    placed.push({ x: sx, y: sy });
    let el = armyPlateEls[n];
    if (!el) { el = document.createElement('div'); el.className = 'co-plate army'; el.onclick = e => { const id = Number((e.currentTarget as HTMLElement).dataset.id); if (e.shiftKey || e.ctrlKey) selectDets(multiDets.includes(id) ? multiDets.filter(i => i !== id) : [...multiDets, id]); else selectDet(id); }; document.body.appendChild(el); armyPlateEls[n] = el; }
    const sel = multiDets.includes(a.id), sig = `${a.id}|${a.n}|${sel}|${color}|${flag}`;
    if (el.dataset.sig !== sig) {
      el.dataset.sig = sig; el.dataset.id = String(a.id); el.classList.toggle('sel', sel);
      el.style.borderLeftColor = color; el.title = `Army ${a.id} · ${a.n} soldiers · click to select`;
      el.innerHTML = `${flag ? `<img class="co-flag" src="${flag}" alt="">` : icon('army', 14, { mono: true })}<span>Army ${a.id}</span><b>${a.n}</b>`;
    }
    if (el.hidden) el.hidden = false;
    if (n === 0 && el.offsetHeight) plateHeight = el.offsetHeight;
    el.style.transform = `translate(${Math.round(sx)}px, ${Math.round(sy)}px) translate(-50%, -100%)`;
    n++;
  }
  for (let i = n; i < armyPlateEls.length; i++) if (!armyPlateEls[i].hidden) armyPlateEls[i].hidden = true;
}

/** Small health bars over wounded soldiers in a fight (friend green, foe red), nearest few only. */
const unitBarEls: HTMLDivElement[] = [];
const woundedList: { x: number; y: number; z: number; hp: number; max: number; side: number; d: number }[] = [];
function updateUnitBars() {
  const list = woundedList; list.length = 0;
  const cx = rig.cam.position.x, cy = rig.cam.position.y, cz = rig.cam.position.z;
  for (const v of allVillages()) { if (v.world.battle_active()) for (const u of v.army.woundedAt() as typeof list) { u.d = (u.x - cx) ** 2 + (u.y - cy) ** 2 + (u.z - cz) ** 2; list.push(u); } }
  list.sort((a, b) => a.d - b.d);   // (the distance is worked out once per soldier, not twice per comparison)
  let n = 0;
  for (const u of list) {
    if (n >= 60) break;
    vtmp.set(u.x, u.y, u.z).project(rig.cam);
    if (vtmp.z >= 1 || Math.abs(vtmp.x) > 1.05 || Math.abs(vtmp.y) > 1.05) continue;
    let el = unitBarEls[n];
    if (!el) { el = document.createElement('div'); el.className = 'unitbar'; el.innerHTML = '<b></b>'; document.body.appendChild(el); unitBarEls[n] = el; }
    if (el.hidden) el.hidden = false;
    const foe = u.side === 1, w = Math.round(Math.max(0, Math.min(1, u.hp / u.max)) * 100) + '%';
    if (el.dataset.f !== String(foe)) { el.dataset.f = String(foe); el.classList.toggle('foe', foe); }
    el.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px, ${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%, -100%)`;   // a transform: no layout
    const fill = el.firstElementChild as HTMLElement; if (fill.style.width !== w) fill.style.width = w;
    n++;
  }
  for (let i = n; i < unitBarEls.length; i++) if (!unitBarEls[i].hidden) unitBarEls[i].hidden = true;
}

/** Move the camera to where the attackers stand. */
function lookAtAttackers(v: Village) {
  const w = v.world, lair = w.battle_lair();
  if (lair.length) { rig.focus(lair[0], lair[1], 55); return; }   // a lair fight is out in the country
  const f = foeTarget(w.battle_units_flat(), w.battle_spawn(), w.battle_angle(), v.ox, v.oz, w.build_radius());   // where they stand now (they march on from where they formed up)
  rig.focus(f.x, f.z, 70);
  trackFoe = { v, until: performance.now() + 5000 };   // and stay with them for a few seconds, unless the player takes the camera
}

/** The camera follows the attackers for a few seconds after a jump to them. Any move of the player's own (mouse, key, wheel) ends it. */
let trackFoe: { v: Village; until: number } | null = null;
for (const ev of ['pointerdown', 'keydown', 'wheel']) addEventListener(ev, () => { trackFoe = null; }, { capture: true, passive: true });
function updateFoeTrack(now: number) {
  if (!trackFoe) return;
  if (now > trackFoe.until || !trackFoe.v.world.battle_active()) { trackFoe = null; return; }
  const c = foeCentroid(battleUnits(trackFoe.v.world));
  if (c) rig.focus(c.x, c.z);
}

/** An arrow at the edge of the screen that points to the attackers while they are out of sight (click it to go there). */
let foeArrowEl: HTMLDivElement | null = null; let foeArrowVillage: Village | null = null;
function updateFoeArrow() {
  let target: { v: Village; x: number; z: number } | null = null;
  for (const v of allVillages()) { if (!v.world.battle_active() || v.world.battle_lair().length) continue; const c = foeCentroid(battleUnits(v.world)); if (c) { target = { v, x: c.x, z: c.z }; break; } }
  if (!target) { if (foeArrowEl) foeArrowEl.hidden = true; return; }
  vtmp.set(target.x, terrain.heightAt(target.x, target.z), target.z).project(rig.cam);
  const e = edgeArrow((vtmp.x * 0.5 + 0.5) * viewW(), (-vtmp.y * 0.5 + 0.5) * viewH(), viewW(), viewH(), vtmp.z > 1);
  if (!foeArrowEl) { foeArrowEl = document.createElement('div'); foeArrowEl.id = 'foearrow'; foeArrowEl.title = 'The attackers are this way: click to look at them'; foeArrowEl.textContent = '➤'; document.body.appendChild(foeArrowEl); foeArrowEl.onclick = () => { if (foeArrowVillage) lookAtAttackers(foeArrowVillage); }; }
  foeArrowVillage = target.v;   // (the click handler reads this: no new closure every frame)
  foeArrowEl.hidden = !e; if (!e) return;
  foeArrowEl.style.transform = `translate(${Math.round(e.x)}px, ${Math.round(e.y)}px) translate(-50%, -50%) rotate(${e.angle}rad)`;   // left/top would make the browser redo the layout every frame
}

/** Field armies that are free to be sent to the fight (not already in it). */
function freeArmyIds(): number[] {
  const f = lv.world.det_flat(), out: number[] = [], guests = guestIds();
  for (let o = 0; o < f.length; o += 17) if (!guests.has(f[o]) && f[o + 8] !== 8 && f[o + 3] + f[o + 4] + f[o + 5] + f[o + 6] + f[o + 7] + f[o + 16] > 0) out.push(f[o]);
  return out;
}
const fieldArmiesFree = () => freeArmyIds().length;

/** Send a field army to the fight at home: it marches to the raiders and joins the defenders. */
async function orderDefend(id: number) {
  const r = await plannedArmyOrder(id, 0, 0, 1);
  if (r === null) return false;
  if (r !== 0) { ui.toast(r === -10 ? 'There is no fight to send them to.' : (MARCH_ERRORS[r] ?? 'No way through to the raiders.'), 'bad'); sound.error(); return false; }
  attackTargets.delete(id); commit({ op: 'defend', idx: id }); sound.click();
  ui.toast('The army marches out to meet the raiders.', 'good');
  return true;
}

/** The standing army leaves its posts and marches out as a field army. */
function doSally() {
  const u = sallyUnits(lv.world.battle_standing());
  if (u.every(n => n === 0)) { ui.toast('Nobody is standing at their post.', 'info'); return; }
  const id = lv.world.det_form(Uint32Array.from(u));
  if (!id) { ui.toast('The soldiers cannot leave their posts just now.', 'bad'); return; }
  commit({ op: 'form', units: u }); lv.afterTick(); selectDet(id); updateHud(); void orderArmies([id], orderDefend);
}

/** The attacker calls off the attack. In a village whose owner is here the owner's own copy carries it out (and tells everybody); in an away village the fight is local. */
/** Pay the raiders at the gates to turn back (a bandit raid on your own village that has not struck yet). The core decides whether it is allowed and affordable; the command lets every copy of the village do the same at this tick. */
function doBribe() {
  if (replay?.target === lv) return;
  const w = lv.world, price = w.bribe_price(), boss = parseBoss(w.battle_boss())?.kind ?? 0, code = w.bribe();
  if (code !== 0) { ui.toast(bribeRefusal(code, price, w.stocks()[GOLD]), 'bad'); return; }
  commit({ op: 'bribe' }); sound.coin(); ui.toast(bribeToast(price, boss), 'info'); afterLocalChange(); battleBanner();
}

function doRetreat(key: string) {
  const r = rivals.get(key); if (!r) return;
  if (r.online) { commit({ op: 'retreat', to: key }); ui.toast('You sound the retreat. Your soldiers fall back.', 'info'); }
  else if (r.village.world.battle_retreat(myTag())) { r.village.afterTick(); ui.toast('You sound the retreat. Your soldiers fall back.', 'info'); }
}

/** Attackers wear their own village's colour (bandits are brown). */
const foeColorOf = (tag: number): number | null => { if (tag === 0) return null; if (tag === myTag()) return lv.army.friend; for (const r of rivals.values()) if (tagOf(r.key) === tag) return r.village.army.friend; return 0xb02a2a; };

function rivalName(tag: number): string { for (const r of rivals.values()) if (tagOf(r.key) === tag) return r.name; return 'Another village'; }

// ---------- PVE: the computer's villages (docs/PVE.md) ----------
/** What a computer village is kept as between visits (its world and its controller), so a reload brings it back as it was instead of growing it again from the world name. */
interface PveKept { rules: string; v: number; epoch: number; tick: number; world: Uint8Array; ai: Uint8Array; sum: number; hash: string }
const pveKey = (key: string) => `pve:${checkpointKey()}:${key}`;
function savePveVillages() {
  for (const r of rivals.values()) {
    if (!r.ai) continue;
    try {
      const world = r.village.world.snapshot(), kept: PveKept = { rules: myRules, v: SYNC_PROTOCOL, epoch: myEpoch ?? 0, tick: Number(r.village.world.tick()), world, ai: r.ai.snapshot(), sum: checksum(world), hash: String(r.village.world.state_hash()) };
      void saveKept(pveKey(r.key), kept);
    } catch (e) { console.warn('Could not keep a computer village.', e); }
  }
}
/** The kept world and controller of a computer village, or null when none was kept, it is of other rules or a restarted history, it is ahead of the player's own village, or it does not check out. */
async function loadPveVillage(key: string, goal: number): Promise<{ world: World; ai: Ai } | null> {
  try {
    const k = await loadKept(pveKey(key)) as PveKept | null;
    if (!k || k.rules !== myRules || k.v !== SYNC_PROTOCOL || k.epoch !== (myEpoch ?? 0) || !(k.tick <= goal) || checksum(k.world) !== k.sum) return null;
    const world = world_restore(k.world); if (!world) return null;
    const ai = Ai.restore(k.ai);
    if (!ai || String(world.state_hash()) !== k.hash) { world.free(); ai?.free(); return null; }
    return { world, ai };
  } catch { return null; }
}

/** Make the two computer villages of a PVE game: each on a site near yours, each with a layout picked at random from the demo layouts, each run by an `Ai` that plays by the player's rules. */
/** The single-player welcome line, shown once the guide has started (see startGame). */
let pveIntro = '';
async function setupPve() {
  const layouts = pickLayouts(worldName, myName, Ai.layout_count()), picks = pickSites(sites, mySite);
  const goal0 = Number(lv.world.tick());
  for (const [n, site] of picks.entries()) {
    const o = siteOrigin(site), key = aiKey(n), name = aiName(worldName, n);
    const kept = goal0 > 0 ? await loadPveVillage(key, goal0) : null;
    const village = new Village(kept?.world ?? new World(seedBig, o.x, o.z), 'rival:' + key, name, false, shared, n ? 0xb08030 : 0xb03030); village.foeColor = foeColorOf;
    village.onReport = rep => onRivalReport(key, rep);
    const ai = kept?.ai ?? new Ai(seedBig, n, layouts[n] ?? n, tagOf(key));
    villagesChanged(); rivals.set(key, { key, peerId: '', name, site, village, online: false, sync: 'computer', tick: 0, log: [], track: new ReplicaTrack(), policy: new ResyncPolicy(), versionOk: true, state: 'ok', confirming: false, forked: false, liar: false, desyncs: 0, resyncs: 0, lastDiag: '', bigJumpAt: 0, failedAt: 0, ai });
    village.setWorld(village.world); refreshTerrain(village.world); village.syncFull(); village.markCaughtUp();
    chainTo(rivals.get(key)!);                 // the road between the two cities, for our armies...
    village.world.link_village(lv.ox, lv.oz);  // ... and for theirs
  }
  // a saved game comes back at its own tick: the computer's villages grow up to it (they are not part of the player's history)
  const goal = Number(lv.world.tick());
  if (goal > 0) {
    ui.progress(90, 'The neighbours are building…');
    for (const r of rivals.values()) {
      while (Number(r.village.world.tick()) < goal) {
        for (let i = 0; i < 400 && Number(r.village.world.tick()) < goal; i++) tickAi(r, false);
        ui.progress(90 + Math.round(8 * Number(r.village.world.tick()) / goal), 'The neighbours are building…'); await nextFrame();
      }
      r.village.syncFull(); r.village.markCaughtUp();
    }
    refreshAll();
  }
  pveIntro = `Two villages near you are run by the computer: ${[...rivals.values()].filter(r => r.ai).map(r => r.name).join(' and ')}. They grow, trade and raid like real players.`;
  updatePeers();
}

/** One tick of a computer village: its world steps, its controller thinks, and what the controller asks of the page (an army at the border) is carried out. */
function tickAi(r: Rival, live = true) {
  const ai = r.ai!, w = r.village.world, t = Number(w.tick());
  if (t % 60 === 0) {   // tell it where its enemy is and what can be seen of it
    const d = Math.min(2900, Math.hypot(lv.ox - r.village.ox, lv.oz - r.village.oz) * 1.15);
    ai.set_target(lv.ox, lv.oz, lv.radius, myTag(), d);
    ai.observe(lv.world.army().reduce((a, n) => a + n, 0) + lv.world.guards());
  }
  w.step(); w.take_events();
  const req = ai.step(w);
  if (!live) return;
  if (req.length) for (const u of raidRequests(req)) aiRaid(r, u);
}

/** The computer's army stands at our border: it attacks the way a player's army does (the same path as another player's `sendatk`). */
function aiRaid(r: Rival, units: number[]) {
  if (replay?.target === lv) { r.ai!.refused(r.village.world, Uint32Array.from(units)); return; }
  const outcome = defendAgainst(r, units);   // (these come from our own copy of the computer's village: what its army really holds)
  if (outcome === 'refuse' || outcome === 'none') r.ai!.refused(r.village.world, Uint32Array.from(units));
}

/** A battle at our village ended: if the attackers were a computer village's army, its survivors go home with the loot. */
function aiReport(rep: number[]) {
  if (!computerVillages || !rep[2]) return;
  for (const r of rivals.values()) if (r.ai && tagOf(r.key) === rep[2]) { r.ai.returned(r.village.world, Uint32Array.from(rep.slice(6, 12)), Int32Array.from(rep.slice(12, 12 + RES.length))); break; }
}

let aiFrame = 0;
function stepAis() {
  if (!computerVillages || replay?.target === lv) return;
  aiFrame++;
  for (const r of rivals.values()) {
    if (!r.ai) continue;
    tickAi(r);
    const w = r.village.world;
    // what the computer's villages send us
    const tag = myTag(), now = Number(lv.world.tick());
    const arrived = w.take_arrivals();
    for (let i = 0; i + 3 < arrived.length; i += 4) {
      if (arrived[i + 1] !== tag || now - arrived[i + 3] > 40) continue;
      const kind = arrived[i], days = arrived[i + 2];
      if (kind <= 2) { answerOffer(r, kind, days); if (!lv.world.has_treaty(tagOf(r.key), kind)) w.treaty_end(tag, kind); }
      else if (!isDiplomaticNews(kind)) ui.toast(arrivedText(kind, r.name, 'you', false), 'good');
    }
    const delivered = w.take_delivered();
    for (let i = 0; i + 2 < delivered.length; i += 3) if (delivered[i + 2] === tag) { const paid = onTrade(r, { op: 'goods', kind: delivered[i], x: delivered[i + 1], tick: now, n: 0 }) ?? 0; if (lv.world.caravan_welcome(tagOf(r.key))) w.settle(delivered[i], delivered[i + 1], tag, paid); else w.caravan_returned(delivered[i], delivered[i + 1], tag); }   // (its own copy settles the sale or gift; a hostile us turns it back)
    if (w.battle_active() || aiFrame % 3 === 0) r.village.afterTick();
  }
}

/** Our caravan reached a computer village: it pays for the goods (or takes them as a gift when it cannot) and we collect what it paid. */
function aiTakesGoods(r: Rival, res: number, amount: number) {
  const their = tagOf(r.key), gift = (res & GIFT) !== 0;
  const paid = r.village.world.receive_goods_from(res, amount, myTag());   // (the computer's village is ours to run: what it pays is what we get)
  if (paid < 0) {   // it will not have goods from somebody it loathes: they come home
    if (lv.world.caravan_returned(res, amount, their)) { void commit({ op: 'carhome', kind: res, x: amount, idx: their }); ui.toast(`${r.name} turned your caravan back. The goods are home again.`, 'bad'); updateHud(); }
    return;
  }
  const was = gift && lv.world.is_awaiting(res, amount, their), awaiting = lv.world.is_awaiting(res, amount, their);
  const got = lv.world.settle(res, amount, their, gift ? 0 : paid);
  if (was) { void commit({ op: 'settle', kind: res, x: amount, idx: their, y: 0 }); ui.toast(`${r.name} accepted your gift.`, 'good'); updateHud(); }
  else if (awaiting && !gift) { void commit({ op: 'settle', kind: res, x: amount, idx: their, y: paid }); ui.toast(got > 0 ? `${r.name} paid ${got} gold for the goods.` : `${r.name} took the goods but had no gold to pay for them.`, got > 0 ? 'good' : 'bad'); updateHud(); }
}

/** An errand of ours reached a computer village: it answers an offer, welcomes an envoy, takes our wedding party or our declaration of war. */
function aiAnswers(r: Rival, kind: number, days: number) {
  const w = r.village.world, mine = myTag(), tag = tagOf(r.key);
  if (kind <= 2) {
    if (w.treaty_acceptable_with(mine, kind, lv.world.honour()) && w.treaty_set(mine, kind, days)) ui.toast(`${r.name} accepts.`, 'good');
    else { lv.world.treaty_end(tag, kind); void commit({ op: 'treaty', idx: tag, kind, y: 0 }); ui.toast(`${r.name} turned the offer down.`, 'info'); }
  } else if (kind === JK.ENVOY) w.hear(kind, mine, false);
  else if (kind === JK.RECLAIM) {   // our bailiff demands our runaways back from a computer town: it decides by its rule (manor_would_return)
    const held = w.manor_harboured(mine) - w.manor_gave_back(mine), n = Math.min(days, held, lv.world.manor_fled_to(tag));
    if (n > 0 && w.manor_would_return(mine) && w.manor_give_back(mine, n) === 0) { if (lv.world.manor_got_back(tag, n) === 0) void commit({ op: 'manor', kind: 4, idx: tag, x: n }); afterLocalChange(); }
    else { w.manor_keep(mine, days); ui.toast(n > 0 ? `${r.name} keeps your runaway villeins and sends your bailiff home empty-handed.` : `Your runaway villeins are no longer in ${r.name}.`, n > 0 ? 'bad' : 'info'); }
  }
}

function records(flat: ArrayLike<number>, stride: number): number[][] {
  const values = Array.from(flat), rows: number[][] = [];
  for (let i = 0; i + stride <= values.length; i += stride) rows.push(values.slice(i, i + stride));
  return rows;
}

function feudalBond(w: World, tag: number) {
  return records(w.bonds_flat(), 7).find(row => row[0] === tag);
}

const standardHomage = 40 + 10 * 64;
function sendFeudal(r: Rival, kind: number, x: number) {
  const idx = tagOf(r.key), y = roadTo(r);
  if (!lv.world.homage_send(idx, kind, x, y)) return false;
  void commit({ op: 'homage', kind, idx, x, y });
  return true;
}

function computerFeudalAid(r: Rival, soldiers: number): boolean {
  const other = r.village.world, mine = myTag(), idx = tagOf(r.key);
  if (lv.world.det_ally_flat().includes(idx)) return false;
  const available = Array.from(other.army());
  const units = available.map(() => 0);
  let remaining = soldiers;
  for (const kind of [0, 1, 2, 3]) {
    const n = Math.min(remaining, Math.floor(available[kind] / 2));
    units[kind] = n;
    remaining -= n;
  }
  if (remaining > 0) return false;
  const id = other.det_form(Uint32Array.from(units));
  if (!id) return false;
  const sent = other.det_send_to(id, mine);
  if (!sent.length) return false;
  if (!lv.world.host_guests(idx, sent)) {
    other.return_refused_army_from(mine, sent);
    return false;
  }
  void commit({ op: 'host', from: r.key, tag: idx, units: Array.from(sent) });
  lv.afterTick();
  ui.toast(`${r.name} sends ${soldiers} soldiers to stand with you.`, 'good');
  return true;
}

function pollHomage() {
  const w = lv.world, mine = myTag(), guestReturns = Array.from(w.guests_due_flat());
  const liege = w.liege_tag(), kin: number[] = [], peace: number[] = [], excommunicated: number[] = [];
  const bishopVassals: number[] = [], rebelLords: number[] = [];
  const houses = [...rivals.values()].filter(r => !r.broken && !r.loading && !r.forked && (r.ai || r.versionOk));
  const spouses = houses.filter(r => w.married_to(tagOf(r.key)));
  for (const r of houses) {
    const tag = tagOf(r.key);
    if (r.village.world.feudal_excommunicated()) excommunicated.push(tag);
    if (r.village.world.bishop_vassal()) bishopVassals.push(tag);
    if (r.village.world.war_lawful(-1) >= 0) rebelLords.push(tag);
    if (w.feudal_peace_broken(tag)) continue;
    if (spouses.some(s => s.village.world.married_to(tag))) kin.push(tag);
    if (liege !== -1 && liege === r.village.world.liege_tag()) peace.push(tag);
  }
  for (const [kind, tags] of [[1, kin], [2, peace], [3, excommunicated], [4, bishopVassals], [5, rebelLords]] as const) {
    const units = [...new Set(tags)].sort((a, b) => a - b).slice(0, 64);
    if (w.feudal_relatives(kind, Int32Array.from(units))) void commit({ op: 'feudal_relatives', kind, units });
  }
  let received = false;
  for (const r of houses) {
    const other = r.village.world, idx = tagOf(r.key);
    const epoch = Sequence.epochOf(r.log);
    if (w.homage_epoch(idx, epoch)) void commit({ op: 'homage_epoch', idx, x: epoch });
    for (const [rot, kind, x] of records(other.homage_letters(mine, w.homage_seen(idx)), 3)) {
      if (!w.homage_receive(idx, rot, kind, x)) break;
      void commit({ op: 'homage', kind, idx, x, rot });
      if (kind === 32 || kind === 33) ui.toast(heardText(kind === 32 ? JK_DEFY : JK.WAR, r.name, x === 1), 'bad');
      else if (kind === 34) {
        if (w.married_to(idx)) ui.toast(arrivedText(JK.MARRIAGE, r.name, 'you', false), 'good');
      }
      else ui.toast(`A herald from ${r.name} has arrived. See the Feudal realm in your town hall.`, 'info');
      received = true;
    }
    for (const [tag, n, held] of records(w.hostage_flat(), 3)) {
      if (tag === idx && held && !w.has_treaty(tag, 1)) sendFeudal(r, 23, n);
    }
    for (const [tag, kind, site] of records(w.homage_inbox(), 4)) {
      if (tag === idx && kind === 25 && other.fief_raider(mine, site)) sendFeudal(r, 26, site);
    }
    if (feudalBond(w, idx)?.[1]) sendFeudal(r, 28, w.realm_flat()[4]);
    for (const [tag, kind, enemy] of records(w.homage_inbox(), 4)) {
      if (tag === idx && kind === 11) sendFeudal(r, 27, enemy);
    }
    if ((r.online || r.ai) && guestReturns.includes(idx) && !w.battle_active()) sendGuestsHome(r, true);
    if (!r.ai) continue;
    const distance = roadTo(r);
    if (other.guests_due_flat().includes(mine) && !other.battle_active()) {
      const returning = Array.from(other.release_guests(mine));
      returnRefusedArmy(returning, r.key);
    }
    for (const [id, kind, arg] of records(w.homage_letters(idx, other.homage_seen(mine)), 3)) {
      if (!other.homage_receive(mine, id, kind, arg)) break;
    }
    for (const [from, kind, terms] of records(other.homage_inbox(), 4)) {
      if (from !== mine) continue;
      if ((kind === 1 || kind === 2) && other.relation_with_honour(mine, w.honour()) >= 0
        && (kind === 1 || w.liege_tag() !== idx)) other.homage_send(mine, kind + 2, terms, distance);
      if (kind === 5) {
        const willing = other.honour() >= 40 && other.relation(mine) >= 20;
        if (willing && computerFeudalAid(r, terms >> 6)) other.homage_send(mine, 20, 0, distance);
        else if (!other.homage_send(mine, 6, 0, distance) && !willing) other.homage_send(mine, 7, 0, distance);
      }
      if (kind === 8 && w.battle_active() && computerFeudalAid(r, 5)) other.homage_send(mine, 15, 0, distance);
      if (kind === 9) other.homage_send(mine, 13, terms, distance);
      if (kind === 18) other.homage_send(mine, 19, 0, distance);
      if (kind === 25 && w.fief_raider(idx, terms)) other.homage_send(mine, 26, terms, distance);
    }
    const bond = feudalBond(other, mine), day = Math.floor(Number(other.tick()) / DAY_TICKS);
    if (bond?.[1]) {
      if (other.battle_active()) other.homage_send(mine, 8, 0, distance);
      other.homage_send(mine, 28, other.realm_flat()[4], distance);
      const relief = other.feudal_relief(mine);
      if (relief) other.homage_send(mine, 29, relief, distance);
      if (records(other.opinion_flat(mine), 3).some(([reason]) => reason === 25) && other.war_lawful_now(mine)) other.journey_start(JK_DEFY, mine, 0, distance);
    }
    if (bond?.[1] === 0) {
      if (day > 0 && day % 10 === 0) other.homage_send(mine, 5, Math.min(5, bond[2] & 63) + 64 * Math.min(5, (bond[2] >> 6) & 127), distance);
      const next = w.realm_flat()[4] + 1;
      if (other.relation(mine) >= 20 && w.realm_flat()[5] >= [0, 150, 350, 700][next]) other.homage_send(mine, 10, next, distance);
    } else if (!bond && day >= 5 && w.realm_flat()[5] > other.realm_flat()[5] + 40 && w.liege_tag() !== idx) {
      other.homage_send(mine, 1, standardHomage, distance);
    }
  }
  if (received) updateSelection();
}

function feudalTreeHtml(): string {
  const members = [{ name: myName, tag: myTag(), w: lv.world }, ...[...rivals.values()]
    .filter(r => !r.loading && !r.broken)
    .map(r => ({ name: r.name, tag: tagOf(r.key), w: r.village.world }))];
  const shown = new Set<number>();
  const branch = (member: typeof members[number]): string => {
    if (shown.has(member.tag)) return '';
    shown.add(member.tag);
    const children = members.filter(child => child.w.liege_tag() === member.tag);
    const title = TITLES[member.w.realm_flat()[4]];
    return `<li>${esc(member.name)} · ${title}${children.length ? `<ul>${children.map(branch).join('')}</ul>` : ''}</li>`;
  };
  const tenants = members.filter(member => member.w.liege_tag() === -1).map(branch).join('');
  const church = members.filter(member => member.w.liege_tag() === -2).map(branch).join('');
  const other = members.filter(member => !shown.has(member.tag)).map(branch).join('');
  return `<ul><li>The Crown${tenants ? `<ul>${tenants}</ul>` : ''}</li>${church ? `<li>The Bishop<ul>${church}</ul></li>` : ''}${other}</ul>`;
}

async function musterFeudalService(tag: number) {
  const w = lv.world, r = [...rivals.values()].find(v => tagOf(v.key) === tag);
  const summons = records(w.homage_inbox(), 4).find(([from, kind]) => from === tag && kind === 5);
  if (!r || !summons || (!r.ai && !r.online) || w.battle_active()) {
    ui.toast('You cannot muster a service army now.', 'info'); return;
  }
  const available = Array.from(w.army()), contingent = available.map(() => 0);
  const fees = records(w.fiefs_flat(), 3).filter(([, kind, holder]) => kind === 3 && !holder).length;
  contingent[3] = Math.min(fees, available[3], 20);
  contingent[0] = Math.min(fees * 4, available[0], 80);
  const want = summons[2] >> 6;
  let left = Math.max(0, want - contingent[0] - contingent[3]);
  for (const kind of [0, 1, 2, 3]) {
    const n = Math.min(left, available[kind] - contingent[kind]);
    contingent[kind] += n;
    left -= n;
  }
  if (left > 0) { ui.toast(`The summons calls for ${want} soldiers. Your barracks are short.`, 'info'); return; }
  const id = w.det_form(Uint32Array.from(contingent));
  if (!id) { ui.toast('There is no room to form the service army.', 'info'); return; }
  void commit({ op: 'form', units: contingent });
  lv.afterTick(); selectDet(id); updateHud();
  if (await orderArmies([id], () => marchOn(id, r.key, r))) ui.toast(`Your service army marches to ${r.name}.`, 'good');
}

function feudalRealmHtml(): string {
  const w = lv.world, bonds = records(w.bonds_flat(), 7), inbox = records(w.homage_inbox(), 4);
  const homageOpen = realmOpen('homage'), fiefsOpen = realmOpen('fiefs');
  if (!homageOpen && !inbox.length && !bonds.length) return realmPreview('homage');
  const [opinion, truce, excommunicated] = w.bishop_flat();
  const button = (label: string, kind: number, tag: number, arg = 0) => {
    const action = `homage:${kind}:${tag}:${arg}`, chapter = realmActionChapter(action);
    return chapter && !realmOpen(chapter) ? '' : `<button class="pbtn" data-act="${action}">${label}</button>`;
  };
  const heir = w.hero_name();
  const court = lv.people.roster().sort((a, b) => a.id - b.id).slice(0, 4)
    .map((person, i) => `${['Steward', 'Marshal', 'Chaplain', 'Reeve'][i]} ${esc(person.name)}`).join(' · ');
  let h = `<div class="act-sec"><h3>Feudal realm</h3><p>Honour ${w.honour()} · ${w.liege_tag() === -1 ? 'Tenant of the Crown' : w.bishop_vassal() ? 'Vassal of the bishop' : 'Holds from a village'}</p>${feudalTreeHtml()}${heir ? `<p>Heir · ${esc(heir)}</p>` : ''}${court ? `<p>${court}</p>` : ''}`;
  for (const r of rivals.values()) {
    const tag = tagOf(r.key), b = bonds.find(row => row[0] === tag), their = r.village.world;
    let actions = '', description = '';
    if (!b) {
      if (w.liege_tag() === -1 && their.liege_tag() !== myTag()) actions += button('Offer homage', 1, tag, standardHomage);
      if (their.liege_tag() === -1 && w.liege_tag() !== tag) actions += button('Invite to do homage', 2, tag, standardHomage);
      actions += button('Offer simple homage', 1, tag, standardHomage + 16384);
      const pending = w.homage_offers(tag);
      for (const kind of pending) actions += button(kind === 1 ? 'Withdraw offer' : 'Withdraw invitation', 31, tag, kind);
    } else {
      description = ` · ${b[1] ? 'Lord' : 'Vassal'} · ${b[2] & 63} service days, ${(b[2] >> 6) & 127} soldiers · ${b[4]} days served`;
      if (b[1] && w.battle_active()) actions += button('Ask for protection', 8, tag);
      if (b[1]) {
        actions += button('Ask consent to marry', 18, tag);
        const relief = w.feudal_relief(tag);
        if (relief) actions += button(`Pay relief (${relief * 15} gold)`, 29, tag, relief);
      }
      if (!b[1]) {
        if (w.aid_available()) actions += button('Ask for aid (50 gold)', 9, tag, 50);
        for (const [other, lord] of bonds) {
          if (homageOpen && other !== tag && !lord && other > tag && r.village.world.war_lawful(other) >= 0)
            actions += `<button class="pbtn" data-act="arbitrate:${tag}:${other}">Order peace between vassals</button>`;
        }
        actions += button('Summon for five days', 5, tag, Math.min(5, b[2] & 63) + 64 * Math.min(5, (b[2] >> 6) & 127));
        if (b[6]) actions += button('Forfeit title (costs vassal 30 honour)', 12, tag);
        const next = their.realm_flat()[4] + 1;
        if (next < w.realm_flat()[4]) actions += button(`Grant ${TITLES[next]}`, 10, tag, next);
        for (const [site, holding, holder] of records(w.fiefs_flat(), 3)) {
          if (holding && !holder && holding !== 3) actions += button(`Grant fief ${site + 1}`, 16, tag, site);
        }
      }
    }
    for (const [site, holding, holder] of records(w.fiefs_flat(), 3)) {
      if (holding && holder === tag) actions += button(`Reclaim fief ${site + 1} (−15 honour without felony)`, 17, tag, site);
    }
    for (const [site, , holder] of records(their.fiefs_flat(), 3)) {
      if (!holder && w.fief_raider(tag, site)) actions += button(`Raid fief ${site + 1}`, 25, tag, site);
    }
    if (w.married_to(tag)) actions += button('Send dowry (50 gold)', 24, tag, 50);
    const hostage = records(w.hostage_flat(), 3).find(([t, , held]) => t === tag && !held);
    if (hostage) description += ` · ${hostage[1]} hostage(s) pledged`;
    else if (w.has_treaty(tag, 1)) actions += button('Pledge one soldier as a hostage', 22, tag, 1);
    for (const [, kind, arg] of inbox.filter(row => row[0] === tag)) {
      if (kind === 1 || kind === 2) actions += button('Accept homage terms', kind + 2, tag, arg) + button('Decline homage', 30, tag, kind);
      if (kind === 5) actions += `<button class="pbtn" data-act="feudal-muster:${tag}">Muster service (${arg >> 6} soldiers)</button>` + button(`Pay ${2 * (arg & 63) * (arg >> 6)} gold scutage (+1 honour)`, 6, tag) + button('Refuse summons (−15 honour)', 7, tag);
      if (kind === 8) actions += '<p>Protection requested. Send an army as guests from the village list.</p>';
      if (kind === 9) actions += button(`Pay aid of ${arg} gold (+1 honour)`, 13, tag, arg);
      if (kind === 11) actions += '<p>Your lord calls for peace with a fellow vassal.</p>';
      if (kind === 18) actions += button('Consent to marriage', 19, tag);
    }
    if (!homageOpen && !actions && !b) continue;
    h += `<p><b>${esc(r.name)}</b> · ${TITLES[their.realm_flat()[4]]} · Honour ${their.honour()}${description}</p><div class="btnrow wrap">${actions}</div>`;
  }
  h += '</div>';
  if (!fiefsOpen) return h + realmPreview('fiefs');
  h += `<div class="act-sec"><h3>The bishop</h3><p>Opinion ${opinion}${excommunicated ? ' · Excommunicated. Chapels give no happiness.' : ''}</p>
    <button class="pbtn" data-act="bishop:${truce ? 0 : 1}">${truce ? 'End' : 'Observe'} the Truce of God</button>
    <p>Starting hostilities on Sunday under the truce costs 20 opinion and 5 honour.</p>
    ${w.bishop_vassal() ? '<button class="pbtn" data-act="bishop:4">Leave the bishop’s protection</button>'
      : opinion >= 20 && w.liege_tag() === -1 && w.realm_flat().subarray(13).includes(4)
        ? '<button class="pbtn" data-act="bishop:3">Do homage to the bishop</button>' : ''}
    <button class="pbtn" data-act="bishop:${w.crown_precedence() ? 5 : 6}">${w.crown_precedence() ? 'Give local service precedence over the Crown' : 'Give Crown service precedence'}</button>
    ${excommunicated ? '<button class="pbtn" data-act="bishop:2">Do penance (300 gold)</button>' : ''}</div>`;
  return h;
}

/** The manor's runaways and the bailiffs of other lords waiting for our answer (see manor.ts). */
const pendingReclaims: Reclaim[] = [];
/** What mixes into each villager's status hash, so villages differ. */
const manorSalt = () => Math.round(lv.ox) * 31 + Math.round(lv.oz);
/** Our runaway villeins who wait for a town go to the nearest chartered town (a village with the market charter): a player's page takes them in when it sees our
 *  command (onTrade), a computer town here and now. */
function placeRunaways() {
  const w = lv.world, n = w.manor_runaways(); if (!n || w.battle_active()) return;
  const towns = [...rivals.values()].filter(r => (r.ai || r.online) && !r.broken && !r.loading).map(r => ({ tag: tagOf(r.key), x: r.village.ox, z: r.village.oz, market: Array.from(r.village.world.realm_flat()).slice(13).includes(0), r }));
  const t = nearestTown(towns, lv.ox, lv.oz); if (!t || w.manor_flee(t.tag, n) !== 0) return;
  if (t.r.ai) { void commit({ op: 'manor', kind: 1, idx: t.tag, x: n }); t.r.village.world.manor_harbour(myTag(), n); }
  else void commit({ op: 'manor', kind: 1, idx: t.tag, x: n, to: t.r.key });
  ui.log(`${n} runaway villein${n === 1 ? '' : 's'} found freedom in ${t.r.name}, a chartered town. You may send a bailiff to demand them back.`, 'bad', Number(w.tick()));
}
/** Name the villager a manor event is about: a villein for flight, the revolt and a return, a newly freed tenant for manumission. */
function manorWho(a: number): string | null {
  const villein = a === 2 || a === 10 || a === 15, free = a === 4; if (!villein && !free) return null;
  return villagerFor(lv.people.roster(), lv.world.manor_flat()[0], villein, manorSalt());
}
/** The Manor section (town hall and Courthouse). */
function manorCardHtml(): string {
  const w = lv.world, m = parseManor(w.manor_flat()), f = w.manor_towns_flat(), j = w.journeys_flat(), towns: TownHeld[] = [];
  for (let i = 0; i + 2 < f.length; i += 3) {
    const tag = f[i], n = f[i + 1] - f[i + 2]; if (n <= 0) continue;
    let riding = false; for (let k = 0; k + 6 < j.length; k += 7) if (j[k] === JK.RECLAIM && j[k + 1] === tag) riding = true;
    towns.push({ tag, name: [...rivals.values()].find(x => tagOf(x.key) === tag)?.name ?? 'a distant town', n, riding });
  }
  return manorHtml(m, { season: w.season(), towns, reclaims: pendingReclaims, coin: resIcon(GOLD) });
}

function stepAwayFights() {
  for (const key of [...awayFights]) {
    const r = rivals.get(key); if (!r || r.online || r.ai) { awayFights.delete(key); continue; }   // (an owner who comes back takes the village over again; a computer village steps by itself, see stepAis)
    const w = r.village.world;
    if (w.battle_active()) { w.step(); r.village.afterTick(); if (!w.battle_active()) { awayFights.delete(key); r.village.afterTick(); } } else { awayFights.delete(key); r.village.afterTick(); }
  }
}

let lentBridges: Set<number> = new Set();   // the drawbridges that are down for an army right now (announced when they go down)
let lastRealmGuideDay = 1;
function stepLocal() {
  const w = lv.world;
  w.step();
  const ev = w.take_events();
  for (let i = 0; i < ev.length; i += 4) {
    const e = ev[i] === 32 ? manorEventText(ev[i + 1], ev[i + 2], manorWho(ev[i + 1])) : EVENT_TEXT(ev[i], ev[i + 1], ev[i + 2]);
    ui.log(e.text, e.tone, ev[i + 3]);
    if (!watch.away) {
      ui.toast(e.text, e.tone);
      if (e.tone === 'bad') sound.alert(); else if (e.tone === 'good') sound.coin();
    }
  }
  const t = Number(w.tick()), day = realmDay(t);
  if (day !== lastRealmGuideDay) {
    const lesson = Object.values(REALM_LESSONS).find(item => item.day === day);
    if (day > lastRealmGuideDay && lesson && !settings().allRealmFeatures && tutorial.showsRealmTips && !watch.away && !document.hidden) {
      ui.toast(`Day ${day} · ${lesson.title} is now open. See ${lesson.where} or use the question mark for help.`, 'info');
    }
    lastRealmGuideDay = day;
    if (lesson) { ui.setFeudalDiplomacy(realmOpen('homage')); updateSelection(); }
  }
  if (t % 4 === 0) updateGoals();
  if (t % 60 === 0) placeRunaways();
  { const l = newlyLent(w.buildings_flat(), lentBridges); lentBridges = l.now; if (l.fresh.length) ui.toast('Lowering the drawbridge for the army', 'info', 'drawbridge'); }
  pollTrade(); if (Number(lv.world.tick()) % 10 === 0) pollHomage(); checkVisits(); checkArrivals(); checkJoinUps(); stepAwayFights(); stepRoyal(); stepAis(); updateDets();
  if (previewShown?.request.reinforce !== undefined && !previewWanted) {
    if (selectedDet !== previewShown.id || !w.battle_active()) cancelMarchPreview();
    else queueMarchPreview(previewShown.id, ...previewShown.request.to);
  }
  if (selectedDet !== null && !previewShown) showRoute();
  if (room && room.peers.size) { const hp = w.state_hash_and_parts(); room.broadcastHash({ tick: t, hash: hp[0].toString(), c: sharedCount, p: Array.from(hp.subarray(1), x => x.toString()), tools: usedTools, e: myEpoch }); }   // (one pass over the world, not two)
  if (t % 15 === 0) { if (covOn) covOverlay(); if (covB !== null || covG) covRefocus(); }
  if (hlShown && t % 15 === 0 || (hlRes.length && !hlOn())) applyHighlight();
  if (t % 3 === 0) { deposits.sync(w.deposits_flat(), w.deposits_asleep()); if (t % 15 === 0) { deposits.attach(w.buildings_flat()); if (camps.sync(w.neutrals_flat())) forestDirtyFlag = true; syncWildState(w); } }
  tickShown = false;   // the scene and the HUD follow once all of this frame's ticks are done (see showTicks)
  if (touchPlacement) { const e = touchPlacementEvent(); if (e) updateGhost(e); showTouchTools(); }
  if (ui.stewardOpen() || watch.review) renderWatch();
  if (forestDirtyFlag) rebuildForest(true);
}

function setSpeed(n: number) {
  if ([...rivals.values()].some(r => r.online)) n = Math.min(n, 1);
  if (n > 0 && watch.review && !document.hidden) watch.resume(performance.now());
  speed = n;
  renderWatch();
  save();
}

const livePlayerBattle = () => lv.world.battle_active() && lv.world.battle_tag() !== 0;
const watchRisk = () => stewardRisks(lv.world.steward_status()[0])[0];

function renderWatch() {
  const playerBattle = livePlayerBattle(), working = watch.working && speed > 0;
  const paused = !!watch.review || (watch.away && !working) || speed === 0;
  ui.setSpeed(playerBattle || working ? 1 : paused ? 0 : speed);
  const status = ui.stewardOpen() ? lv.world.steward_status() : undefined;
  ui.setSteward({ mode: watch.mode, report: watch.review, paused, playerBattle, status, market: !!status && lv.world.market_goods().length > 0 });
}

function stewardAction(action: StewardAction) {
  if (replay?.target === lv) return;
  if (action === 'open') { ui.openSteward(); renderWatch(); return; }
  if (action === 'pause' || action === 'steward') { watch.mode = action; renderWatch(); writeSave(); return; }
  switch (action) {
    case 'resume': setSpeed(speed || 1); break;
    case 'food': ui.openFlow(-2); break;
    case 'wood': ui.openWinter(); updateHud(); break;
    case 'work': ui.openWork(); break;
    case 'ruins': {
      const index = lv.world.recovery_ruin();
      if (index < 0) break;
      const ruin = lv.world.ruins_flat(), x = ruin[index * 6], z = ruin[index * 6 + 1];
      rig.focus(x, z, 42); selectRuin(index);
      break;
    }
    case 'market': {
      const f = lv.world.buildings_flat();
      for (let i = 0; i < f.length; i += STRIDE) if (f[i] === 28) {
        rig.focus(f[i + 2], f[i + 3], 45); selectBuilding(i / STRIDE);
        break;
      }
      break;
    }
  }
}

function playerPresent() {
  if (document.hidden) return;
  const now = performance.now(), before = watch.review;
  watch.observe(now, false);
  const wasAway = watch.away;
  watch.present(now);
  if (watch.review !== before) {
    if (watch.review && replay?.target !== lv) ui.openSteward();
  }
  if (wasAway) renderWatch();
}

function startVillageWatch() {
  for (const type of ['pointerdown', 'pointermove', 'keydown', 'wheel']) {
    addEventListener(type, playerPresent, { passive: true, capture: true });
  }
  const persist = () => { clearTimeout(saveTimer); writeSave(); savePending(); checkpoint(true); for (const r of rivals.values()) saveRivalCopy(r); };
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) { watch.observe(performance.now(), true); persist(); }
    else playerPresent();
  });
  addEventListener('pagehide', () => { watch.observe(performance.now(), true); persist(); });
  addEventListener('flanders:persist', () => persist());   // the graphics were taken away (boot.ts): save before anything else can go wrong
  addEventListener('flanders:graphics', () => { if (lv) { refreshAll(); lv.afterTick(); } });   // ...and given back: every mesh is uploaded again
  addEventListener('pageshow', e => { if (e.persisted) playerPresent(); });
}

// ---------- selection & placement ----------
function selectKind(k: number | null) {
  touchPlacement = null;
  blockRings.forEach(r => (r.visible = false));
  placedPointer = null;
  if (k !== null) cancelMarchPreview();
  if (k !== null && pendingBattleOrder) setPendingBattleOrder(null);
  zoneIdx = null; rallyPick = null; selectedKind = k; ui.markSelected(k); penReset(); roadReset(); drawPenBar(); drawLevelBar(); lv?.nodes.setActive(k === 37); levelCode = 99;
  showTouchTools();
  if (ghost) { scene.remove(ghost); ghost.traverse(o => { const m = o as THREE.Mesh; m.geometry?.dispose(); const mat = m.material as THREE.Material | undefined; if (mat && m.userData.ghostMat) mat.dispose(); }); ghost = null; }
  terrain.clearPreview(); previewKey = ''; if (ghostRing) ghostRing.visible = false; if (levelDisc) levelDisc.visible = false; anchorGhost?.hide(); anchorKey = ''; covGhost(null); if (builderRangeRing) builderRangeRing.visible = false;
  snapGhost?.clear(); stairGhost?.clear(); ghostBox = null;
  paintTool.cancel(); paintTool.drawBar(k === PAINT_TOOL);
  if (k === PLANT_TOOL || k === PAINT_TOOL) { selectedIdx = null; updateSelection(); ui.hint(placeHint(k)); }
  else if (k === LEVEL_TOOL) { selectedIdx = null; updateSelection(); ui.setLevelCost(Array.from(World.level_cost_flat(levelR))); ui.hint(placeHint(k)); }
  else if (k !== null) {
    selectedIdx = null; updateSelection();
    // the ghost is the real building (same textures and shape), tinted green or red, so what you see is what you get
    makeGhost(k, false);
    { const g0 = ghost!; g0.updateMatrixWorld(true); const bb = new THREE.Box3().setFromObject(g0), sz = bb.getSize(new THREE.Vector3()), c = bb.getCenter(new THREE.Vector3()); ghostBox = bb.isEmpty() ? null : { w: Math.max(1, sz.x), d: Math.max(1, sz.z), h: Math.max(1, Math.min(sz.y, 9)), ox: c.x, oz: c.z }; }
    ui.hint(placeHint(k));
  } else ui.hint(null);
}

/** The ghost of building `k`: the real model, tinted (green or red later). `inWall`: a tower standing in a wall, its top alone (render/buildings.ts `tower`). */
let ghostInWall = false;
function makeGhost(k: number, inWall: boolean) {
  if (ghost) { scene.remove(ghost); ghost.traverse(o => { const m = o as THREE.Mesh; m.geometry?.dispose(); const mat = m.material as THREE.Material | undefined; if (mat && m.userData.ghostMat) mat.dispose(); }); }
  ghost = buildModel(k, 0, 0x2f5fa8, 0, 0, undefined, true, [], 0, inWall); ghost.visible = false; ghostInWall = inWall;
  ghost.traverse(o => { const m = o as THREE.Mesh; if (!m.isMesh) return; const c = (m.material as THREE.MeshStandardMaterial).clone(); m.userData.ghostMat = true; c.transparent = true; c.opacity = 0.86; c.emissive = new THREE.Color(0x22cc55); c.emissiveIntensity = 0.32; m.material = c; m.castShadow = false; m.receiveShadow = false; });
  scene.add(ghost); ghostCode = 99; previewKey = '';
}

/** An amenity (park, well, garden, chapel, market, courthouse): how many villagers each tier step serves and the most happiness it gives (`amenities_flat`, from the core). */
let amenityTable: Map<number, { serves: number; max: number }> | null = null;
function amenityOf(kind: number) {
  if (!amenityTable) { amenityTable = new Map(); const a = amenities_flat(); for (let i = 0; i + 2 < a.length; i += 3) amenityTable.set(a[i], { serves: a[i + 1], max: a[i + 2] }); }
  return amenityTable.get(kind) ?? null;
}
/** Amounts per day at full staffing (a cycle is `cycle` ticks, a day 240), with the building's speed upgrades (`speed` in percent). A better building runs the same recipe
 *  faster (`tier_pace_of`, from the core: 100, 250, 400, 600%) with 1, 2, 3, 4 times the workers. */
function perDay(d: { cycle: number }, a: [number, number][], tier: number, speed = 100): [number, number][] { const pace = tier_pace_of(tier); return a.map(([r, n]) => [r, Math.round(n * 240 / d.cycle * speed / 100 * pace / 100)]); }
/** What a producer makes and uses per day at its present tier, and the same at the next one. */
function perDayHtml(d: { cycle: number; maxTier: number; jobs: number }, tier: number, recipe: { inputs: [number, number][]; outputs: [number, number][] }, pace: number[] = [100, 100, 100]): string {
  const speed = Math.round(pace[0] * pace[1] * pace[2] / 10000), why = [pace[0] > 100 ? `upgrades +${pace[0] - 100}%` : '', pace[1] < 100 ? 'no road to the castle: half pace' : '', pace[2] < 100 ? `crew ${pace[2]}% staffed` : ''].filter(Boolean);
  const paceNote = speed !== 100 ? `<p class="muted">Work pace ${speed}% (${why.join(', ')}). Included below.</p>` : '';
  const cell = (a: [number, number][], sign: string) => a.map(([r, n]) => `${resIcon(r)} ${sign}${n}`).join(' ');
  const stat = (label: string, now: [number, number][], next: [number, number][] | null, sign: string) =>
    `<div class="stat"><b>${cell(now, sign)}</b><span>${label}</span>${next ? `<small class="muted">Next tier: ${cell(next, sign)}</small>` : ''}</div>`;
  const up = tier < d.maxTier;
  return `${paceNote}<div class="stats">${stat('Makes per day', perDay(d, recipe.outputs, tier, speed), up ? perDay(d, recipe.outputs, tier + 1, speed) : null, '+')}${recipe.inputs.length ? stat('Uses per day', perDay(d, recipe.inputs, tier, speed), up ? perDay(d, recipe.inputs, tier + 1, speed) : null, '−') : ''}</div>`;
}

function placeHint(k: number) {
  if (k === PAINT_TOOL) return paintTool.hintText(touchInput);
  if (k === PLANT_TOOL) return `Plant trees, ${plantR} wide — click to plant (1 wood a tree, young trees take a day and a half to grow) · R changes the size · Esc stops`;
  if (touchInput && k !== LEVEL_TOOL && k !== 37 && (!PEN_SPACING[k] || penShape === 'line')) return `${defs[k].name} · Tap to position, drag the preview to move it, then choose Build here.${k === 35 ? ' The pier turns toward open water.' : ''}`;
  if (k === 35) return 'Port · Choose a shoreline. The pier turns toward open water automatically.';
  if (k === LEVEL_TOOL) return `Level ground, ${levelR} wide, to ${levelH < 0 ? 'the land round it (Auto)' : 'height ' + levelH.toFixed(1)} — click to level the patch: pits are filled, bumps cut, ditches and earthworks inside taken away · set the Target height in the bar · R changes the size · Esc cancels`;
  if (k === 24) return `Moat ${(1 + 0.13 * moatWidth).toFixed(1)}× wide — press R to make it thinner or broader · ${SHAPES.find(x => x.id === penShape)?.hint ?? ''} · Alt = any angle · Esc cancels`;
  if (isEarthwork(k)) return `${defs[k].name} · ${earthworkH < 0 ? 'Auto (' + (k === 33 ? '+2.2' : '−2.2') + ')' : 'target height ' + levelHeightLabel(earthworkH)} · ${SHAPES.find(x => x.id === penShape)?.hint ?? ''} · Esc cancels`;
  if (PEN_SPACING[k]) return `${defs[k].name} · ${SHAPES.find(x => x.id === penShape)?.hint ?? ''} · hold Alt for any angle · Esc cancels`;
  if (k === 37) return 'Road — click the points of the road: it runs in a smooth curve through them · lay it from the ring of a building to the castle: workplaces need a road to the castle (or stand in its yard) to work at full pace · its ends snap onto nodes (the rings at the edge of a building, the four sides of a plaza) and onto other roads · double-click or Enter to build · right-click takes the last point back · Esc cancels';
  if (k === 22) return 'Gate — click a wall piece to turn it into a gate · Esc cancels';
  if (k === 23) return 'Drawbridge — place it across a moat · R rotates · Esc cancels';
  return `${defs[k].name} — click to place · R rotates · Esc cancels`;
}

/** A gate beside a moat gets a drawbridge across the water in front of it (the way out of the village). */
function autoBridge(gx: number, gy: number) {
  const w = lv.world, f = w.buildings_flat(), l = Math.hypot(gx, gy) || 1, ux = gx / l, uz = gy / l, ox = w.origin_x(), oy = w.origin_y();
  let best: { x: number; y: number; d: number } | null = null;
  for (let i = 0; i < f.length; i += 10) if (f[i] === 24 || f[i] === 32 || f[i] === 23) {
    if (f[i] === 23) return;                                                       // there is one already
    const px = f[i + 2] - ox, py = f[i + 3] - oy, d = Math.hypot(px - gx, py - gy);
    if (d < 11 && ((px - gx) * ux + (py - gy) * uz) > d * 0.6 && (!best || d < best.d)) best = { x: px, y: py, d };
  }
  if (!best) return;
  const rot = ((Math.round(Math.atan2(ux, uz) / (Math.PI / 4)) % 8) + 8) % 8, bx = Math.round(best.x), by = Math.round(best.y);
  if (w.place(23, bx, by, rot) >= 0) { commit({ op: 'place', kind: 23, x: bx, y: by, rot }); ui.toast('A drawbridge now spans the moat in front of the gate.', 'good'); }
}

/** A tower or gate dropped onto a wall run takes the place of the wall piece nearest the pointer (`demolish`, then `place` where it stood), turned along the run,
 *  and the run closes up to it: the core joins the pieces either side to it (wallnet.rs: a gate's doorway lies square to them, a tower is joined from within
 *  TOWER_REACH). The pieces it would be joined to come from the same linking the drawn wall uses (wallgraph.ts), with the spans of wall that would meet it
 *  (from each neighbour's post to the tower's face or the gate's pillar) for the preview. Null when no wall piece is near enough. */
interface WallSnap { idx: number; x: number; z: number; rot: number; spans: { ax: number; az: number; bx: number; bz: number; ok: boolean }[]; look: Extract<PenLook, { kind: 'wall' }>; base: OBox[] }
let wallSnapCache: { key: string; snap: WallSnap | null } | null = null;
function wallSnap(kind: number, x: number, z: number): WallSnap | null {
  const w = lv.world, f = w.buildings_flat();
  let best = -1, bd = kind === 3 ? 4 : 3;
  for (let i = 0; i < f.length; i += 10) if (f[i] === 2) { const d = Math.hypot(f[i + 2] - x, f[i + 3] - z); if (d < bd) { bd = d; best = i / 10; } }
  if (best < 0) return null;
  const key = `${kind}:${best}:${w.building_count()}:${w.terrain_version()}`;
  if (wallSnapCache?.key === key) return wallSnapCache.snap;
  const o = best * 10, px = f[o + 2], pz = f[o + 3];
  const nodes: { x: number; z: number; kind: number; tier: number }[] = []; let me = -1;
  for (let i = 0; i < f.length; i += 10) if (f[i] === 2 || f[i] === 21 || f[i] === 22 || f[i] === 3) { if (i === o) me = nodes.length; nodes.push({ x: f[i + 2], z: f[i + 3], kind: f[i], tier: f[i + 1] }); }
  const nb = [...linkWalls(nodes).adj[me]].map(j => nodes[j]).filter(n => (n.kind === 2 || (n.kind === 22 && kind === 3) || (n.kind === 3 && kind === 22)) && (kind !== 3 || Math.hypot(n.x - px, n.z - pz) <= TOWER_REACH));
  let ang = f[o + 4] * Math.PI / 4;
  if (nb.length >= 2) ang = Math.atan2(-(nb[1].z - nb[0].z), nb[1].x - nb[0].x); else if (nb.length === 1) ang = Math.atan2(-(nb[0].z - pz), nb[0].x - px);
  const trim = kind === 3 ? towerTrim(0) : GATE_HALF + 0.7, spans: WallSnap['spans'] = [];
  for (const n of nb) {
    if (n.kind !== 2) continue;
    const d = Math.hypot(px - n.x, pz - n.z) || 1, ux = (px - n.x) / d, uz = (pz - n.z) / d;
    if (d - trim > 0.3) spans.push({ ax: n.x, az: n.z, bx: px - ux * trim, bz: pz - uz * trim, ok: true });
  }
  const tier = Math.min(3, nb.length ? Math.max(...nb.map(n => n.tier)) : f[o + 1]);
  // a tower in a wall is its top alone on a block of that wall's masonry up to its platform (render/walls.ts): the preview shows the block, and the ghost is the top alone
  const base: OBox[] = [];
  if (kind === 3 && nb.length) { const g = terrain.heightAt(px, pz), d = Math.hypot(nb[0].x - px, nb[0].z - pz) || 1, half = towerBaseHalf(0); base.push({ cx: px, cz: pz, ux: (nb[0].x - px) / d, uz: (nb[0].z - pz) / d, hl: half, hw: half, y0: g - 0.3, y1: g + TOWER_FLOOR[0] }); }
  const snap = { idx: best, x: px, z: pz, rot: ((Math.round(ang / (Math.PI / 4)) % 8) + 8) % 8, spans, look: { kind: 'wall' as const, h: WALL_TOP[tier], thick: WALL_THICK[tier] }, base };
  wallSnapCache = { key, snap };
  return snap;
}

/** The pieces a pen stroke lays along an outline (corners in order, closed or not): spaced for the kind, one on every corner, each turned along the way it runs. */
function penBuild(kind: number, pts: P[], closed: boolean) {
  const sp = PEN_SPACING[kind], out: { dx: number; dy: number; x: number; z: number; rot: number }[] = [], seen = new Set<string>();
  for (const q of samplePath(pts, closed, sp)) {
    const dx = Math.round(q.x - lv.ox), dy = Math.round(q.z - lv.oz), key = `${dx},${dy}`; if (seen.has(key)) continue; seen.add(key);
    out.push({ dx, dy, x: lv.ox + dx, z: lv.oz + dy, rot: kind === 24 ? moatWidth : rotOf(q.heading) });
  }
  return out;
}

/** The outline the pen would draw right now: a straight run, the clicked corners plus the pointer, or a figure dragged out. Null when there is nothing to draw yet. */
function penOutline(a: P | null, to: P, free: boolean): { pts: P[]; closed: boolean } | null {
  if (penShape === 'path') {
    if (!penPath.length) return null;
    const last = penPath[penPath.length - 1], next = free ? to : snap45(last, to);
    if (closesPath(penPath, to, 3.5)) return { pts: [...penPath], closed: true };
    return { pts: [...penPath, next], closed: false };
  }
  if (!a) return null;
  if (isFigure(penShape)) return { pts: figureOutline(penShape, a, to), closed: true };
  return { pts: [a, free ? to : snap45(a, to)], closed: false };
}

/** How the pen's preview draws a stroke of this kind: walls and fences as the joined run that will stand (a new wall piece is a palisade), moats and rivers as the
 *  band of the cut (the floor and its bank, as the core digs it), anything else as a post for each piece. */
function penLook(kind: number): PenLook {
  if (kind === 2) return { kind: 'wall', h: WALL_TOP[0], thick: 0.8 };
  if (kind === 21) return { kind: 'wall', h: 1.3, thick: 0.35 };
  if (kind === 24) return { kind: 'ditch', width: 2 * (3.0 * (1 + 0.13 * moatWidth) + 1.6) };
  if (kind === 32) return { kind: 'ditch', width: 2 * (2.0 + 1.6) };
  if ((kind === 0 || kind === 1 || kind === 30) && ghostBox) return { kind: 'boxes', ...ghostBox };   // houses, farms, gardens: the footprint of the building, turned as it will stand
  return { kind: 'posts' };
}

let penPreviewKey = '';
function penPreviewUpdate(kind: number, o: { pts: P[]; closed: boolean }) {
  const pieces = penBuild(kind, o.pts, o.closed).slice(0, 400), w = lv.world;
  // rebuilt only when the stroke's pieces (or the village) change, not on every move of the pointer within a cell
  const key = `${kind}:${o.closed}:${earthworkH}:${moatWidth}:${w.building_count()}:${w.tick()}:${pieces.map(p => `${p.dx},${p.dy},${p.rot}`).join(';')}`;
  if (key === penPreviewKey) return; penPreviewKey = key;
  // green means the stroke lays it: the check is the batch's own (each piece with the pieces before it standing and paid for, World.place_batch_check)
  let codes: number[];
  if (isEarthwork(kind) && earthworkH >= 0) {
    const stocks = Array.from(w.stocks()), afford = Math.min(...defs[kind].cost.map(([r, n]) => Math.floor(stocks[r] / Math.max(1, n))), 9999);
    codes = pieces.map((p, i) => i < afford ? placementCheck(w, kind, p.dx, p.dy) : -6);
  } else codes = Array.from(w.place_batch_check(Int32Array.from(pieces.flatMap(p => [kind, p.dx, p.dy, p.rot]))));
  let good = 0; const view = pieces.map((p, i) => { const ok = codes[i] === 0; if (ok) good++; return { x: p.x, z: p.z, ok, rot: p.rot }; });
  penPreview.set(view, o.closed ? [...o.pts, o.pts[0]] : o.pts, penLook(kind), o.closed);
  const cost = defs[kind].cost.map(([r, n]) => `${n * good} ${RES[r].name.toLowerCase()}`).join(', ');
  ui.hint(`${defs[kind].name}: ${good} of ${pieces.length} pieces can be laid${good ? ' · ' + cost : ''} · ${penShape === 'path' ? 'double-click or Enter to build' : 'release to build'} · Alt = any angle`, good === 0);
}

function penCommit(kind: number, o: { pts: P[]; closed: boolean }) {
  const pieces = penBuild(kind, o.pts, o.closed).slice(0, 400); let placed = 0, blocked = 0, broke = false;   // one stroke lays at most 400 pieces
  // the whole stroke is one batch: the paths are worked out once at the end, and it is sent as one signed command
  const items = pieces.flatMap(p => [kind, p.dx, p.dy, p.rot]), flat = Int32Array.from(items);
  const manual = isEarthwork(kind) && earthworkH >= 0;
  const codes = manual ? lv.world.place_batch_height(flat, earthworkH) : lv.world.place_batch(flat);
  for (const code of codes) { if (code >= 0) placed++; else if (code === -6) broke = true; else blocked++; }
  if (placed) commit(manual ? { op: 'batch', units: items, h: earthworkH } : { op: 'batch', units: items });
  if (placed) { afterLocalChange(); sound.place(2); const last = pieces[pieces.length - 1]; placedFx(kind, last.x, last.z); updateHud(); }
  ui.toast(placed ? `${placed} × ${defs[kind].name.toLowerCase()} built${broke ? ' — you ran out of materials' : blocked ? ` (${blocked} blocked)` : ''}.` : broke ? 'Not enough resources.' : 'Nothing could be built there.', placed ? 'good' : 'bad');
}

/** Stop drawing: forget the corners and the preview. */
function penReset() { penStart = null; penPath = []; penPreview?.clear(); penPreviewKey = ''; }

/** The row of drawing modes shown while a wall, fence, moat or earthwork is selected: line, path of corners, and ready-made figures. */
function setPenShape(sh: Shape) { penShape = sh; penReset(); drawPenBar(); showTouchTools(); if (selectedKind !== null) ui.hint(placeHint(selectedKind)); }
function drawPenBar() {
  let bar = document.getElementById('penbar');
  if (selectedKind === null || !PEN_SPACING[selectedKind]) { bar?.remove(); return; }
  if (!bar) {
    bar = document.createElement('div'); bar.id = 'penbar'; bar.className = 'tool-panel';
    bar.onclick = e => { const b = (e.target as HTMLElement).closest<HTMLElement>('[data-shape]'); if (b) setPenShape(b.dataset.shape as Shape); };
    document.getElementById('tool-dock')!.appendChild(bar);
  }
  bar.innerHTML = SHAPES.map(sh => `<button data-shape="${sh.id}" title="${sh.label}: ${sh.hint}" style="cursor:pointer;min-width:44px;padding:5px 6px;border-radius:5px;border:1px solid ${sh.id === penShape ? '#ffe08a' : '#6d5a38'};background:${sh.id === penShape ? '#7a5a22' : '#2a2014'};color:#f1e4c3;font:16px system-ui,sans-serif"><span style="display:block;line-height:0;height:24px">${icon(sh.icon, 24, { mono: true })}</span><span style="font-size:12px">${sh.label}</span></button>`).join('');
}

/** While the pointer is on the Upgrade button: an outline of the bigger building (green when there is room, red with the neighbours in the way marked red too). */
function showUpgradeOutline(on: boolean) {
  if (growRing.visible) ui.hint(null);
  growRing.visible = false; blockRings.forEach(r => (r.visible = false));
  if (!on || selectedIdx === null) return;
  const w = lv.world, f = w.buildings_flat(), o = selectedIdx * 10; if (o >= f.length) return;
  const kind = f[o], tier = f[o + 1]; if (tier >= defs[kind].maxTier) return;
  const fa = footprint(kind, tier), fb = footprint(kind, tier + 1); if (fb <= fa + 0.01) return;
  const blockers = Array.from(w.upgrade_blockers(selectedIdx));
  growRing.set(f[o + 2], f[o + 3], fb + 1.1); growRing.visible = true;
  (growRing.material as THREE.MeshBasicMaterial).color.setHex(blockers.length ? 0xff8a5a : 0x9dffb0);
  blockers.slice(0, blockRings.length).forEach((b, i) => { const q = b * 10; blockRings[i].set(f[q + 2], f[q + 3], footprint(f[q], f[q + 1]) + 1.1); blockRings[i].visible = true; });
  if (blockers.length) ui.hint(`Not enough room: ${blockers.length} building${blockers.length > 1 ? 's' : ''} in the way (marked red). Demolish ${blockers.length > 1 ? 'them' : 'it'} to upgrade.`, true);
}
// --- Coverage: how far wells, builders' yards and towers reach. Every number comes from the core (`effect_radii`, radii.rs); nothing here repeats one. ---
const K_WELL = 16, K_TOWER = 3, K_KEEP = 26, K_YARD = 20, WALL_KINDS: ReadonlySet<number> = new Set([2, 22]), NO_FIRE_CHECK: ReadonlySet<number> = new Set([2, 21, 22, 23, 37, 38, 44]);
const radiiCache = new Map<number, Radius[]>();
/** Building `i`'s radii as they stand: a stone wall piece with crossbowmen on it adds their reach. */
function radiiAt(i: number): Radius[] {
  const w = lv.world, f = w.buildings_flat(), o = i * STRIDE, kind = f[o], tier = f[o + 1], base = radiiOf(kind, tier);
  return kind === WALL_KIND ? withBolts(base, w.garrison_flat()[i] ?? 0, units[CROSSBOW_UNIT].range, units[1].range) : base;
}
const radiiOf = (kind: number, tier: number): Radius[] => { const key = kind * 8 + Math.min(tier, 7); let r = radiiCache.get(key); if (!r) { r = parseRadii(effect_radii(kind, tier)); radiiCache.set(key, r); } return r; };
let covOn = false, covB: number | null = null, covG: { x: number; z: number } | null = null;
let covFocus!: RadiusRings, covAll!: RadiusRings; const covTints: SelectionMark[] = [], COV_TINT_MAX = 120;
const covLabels: { el: HTMLElement; x: number; z: number; on: boolean }[] = [];
function covInit() { covFocus = new RadiusRings(terrain, 12); covAll = new RadiusRings(terrain, 160); scene.add(covFocus.group, covAll.group); }
function covLabel(n: number, text: string, x: number, z: number) {
  const l = covLabels[n] ?? (covLabels[n] = (() => { const el = document.createElement('div'); el.className = 'lbl cov'; el.hidden = true; ui.labels.appendChild(el); return { el, x: 0, z: 0, on: false }; })());
  if (l.el.textContent !== text) l.el.textContent = text;
  l.x = x; l.z = z; l.on = true;
}
/** Rings (and their words) for what is being placed, selected or hovered: only on a change, never per frame. */
function covRefocus() {
  if (!covFocus || !lv) return;
  covFocus.begin(); for (const l of covLabels) l.on = false;
  let nl = 0;
  const show = (x: number, z: number, radii: Radius[], note = '') => {
    for (const e of radii) covFocus.add(x, z, e.r, e.fx);
    for (const d of describeRadii(radii)) { const anchor = Math.max(...radii.filter(e => d.fx.includes(e.fx)).map(e => e.r)); covLabel(nl++, d.text + (d.fx.includes(FX_SHOOT) ? note : ''), x, z - anchor); }
  };
  if (selectedKind !== null) { if (covG) show(covG.x, covG.z, radiiOf(selectedKind, 0)); }
  else {
    const w = lv.world, n = w.building_count(), f = w.buildings_flat(), gar = w.garrison_flat();
    for (const i of covB === selectedIdx ? [selectedIdx] : [selectedIdx, covB]) {
      if (i === null || i >= n) continue;
      const o = i * STRIDE, kind = f[o], tier = f[o + 1];
      show(f[o + 2], f[o + 3], radiiAt(i), (kind === K_TOWER || kind === K_KEEP) && gar[i] === 0 ? ' · no archers inside yet' : '');
    }
  }
  covFocus.end();
}
function covHover(i: number | null) { if (i === covB) return; covB = i; covRefocus(); }
function covGhost(p: { x: number; z: number } | null) { if (!p) { if (!covG) return; covG = null; covRefocus(); return; } if (covG && covG.x === p.x && covG.z === p.z) return; covG = p; covRefocus(); }
/** The "Show coverage" overlay: every well's and manned tower's rings, an amber mark on buildings no well reaches, a red one on wall pieces no manned tower covers. Rebuilt on a change and every few ticks. */
function covOverlay(announce = false) {
  if (!covAll || !lv) return;
  covAll.begin(); let nt = 0;
  const tint = (x: number, z: number, r: number, kind: number, padH: number, color: number) => {
    if (nt >= COV_TINT_MAX) return;
    const m = covTints[nt] ?? (covTints[nt] = (() => { const k = new SelectionMark(terrain); scene.add(k); return k; })());
    m.set(x, z, r, kind, padH); (m.material as THREE.MeshBasicMaterial).color.setHex(color); m.visible = true; nt++;
  };
  let unwelled = 0, bare = 0, towers = 0;
  if (covOn) {
    const w = lv.world, f = w.buildings_flat(), gar = w.garrison_flat(), n = f.length / STRIDE, manned: { x: number; z: number; r: number }[] = [];
    for (let i = 0; i < n; i++) {
      const o = i * STRIDE, kind = f[o], tier = f[o + 1];
      if (kind === K_WELL) { for (const e of radiiOf(kind, tier)) if (e.fx === FX_FIRE_FULL || e.fx === FX_FIRE_HALF) covAll.add(f[o + 2], f[o + 3], e.r, e.fx); }
      else if (kind === K_YARD && f[o + 8] > 0) { for (const e of radiiOf(kind, tier)) covAll.add(f[o + 2], f[o + 3], e.r, e.fx); }
      else if ((kind === K_TOWER || kind === K_KEEP) && gar[i] > 0) { const e = radiiOf(kind, tier).find(q => q.fx === FX_SHOOT); if (e) { covAll.add(f[o + 2], f[o + 3], e.r, e.fx); manned.push({ x: f[o + 2], z: f[o + 3], r: e.r }); towers++; } }
    }
    const wr = radiiOf(K_WELL, 0), full = wr.find(e => e.fx === FX_FIRE_FULL)?.r ?? 0, half = wr.find(e => e.fx === FX_FIRE_HALF)?.r ?? 0;
    const open = uncoveredByWells(f, K_WELL, full, half, (k, t) => !NO_FIRE_CHECK.has(k) && flammability_of(k, t) >= 0.1);
    for (const i of open) { const o = i * STRIDE; tint(f[o + 2], f[o + 3], footprint(f[o], f[o + 1]) + 1.1, f[o], f[o + 5], 0xffb23a); }
    unwelled = open.length;
    if (towers) { const gaps = wallsOutOfReach(f, WALL_KINDS, manned); for (const i of gaps) { const o = i * STRIDE; tint(f[o + 2], f[o + 3], footprint(f[o], f[o + 1]) + 0.9, f[o], f[o + 5], 0xff4a3a); } bare = gaps.length; }
  }
  covAll.end(); for (let i = nt; i < covTints.length; i++) covTints[i].visible = false;
  if (announce && covOn) ui.toast(`Coverage: ${unwelled ? `${unwelled} building${unwelled > 1 ? 's' : ''} no well reaches (amber)` : 'every building that can burn has a well within reach'}${towers ? ` · ${bare ? `${bare} wall piece${bare > 1 ? 's' : ''} no manned tower covers (red)` : 'every wall piece is covered by an archer tower'}` : ' · no tower has archers stationed in it'}.`, unwelled || bare ? 'info' : 'good');
}
function toggleCoverage() { covOn = !covOn; ui.setCoverageToggle(covOn); covOverlay(true); }
const cvec = new THREE.Vector3();
/** Move the few labels beside the focus rings to where their ground points are on the screen. */
function updateCovLabels() {
  for (const l of covLabels) {
    if (!l.on) { if (!l.el.hidden) l.el.hidden = true; continue; }
    cvec.set(l.x, terrain.heightAt(l.x, l.z) + 1, l.z).project(rig.cam);
    const on = cvec.z < 1 && Math.abs(cvec.x) < 1 && Math.abs(cvec.y) < 1; l.el.hidden = !on; if (!on) continue;
    l.el.style.left = Math.round((cvec.x * 0.5 + 0.5) * viewW()) + 'px'; l.el.style.top = Math.round((-cvec.y * 0.5 + 0.5) * viewH()) + 'px';
  }
}
/** The radii of a building as lines with icons, for its panel. */
function reachHtml(kind: number, tier: number, idx: number | null = null): string {
  const lines = describeRadii(idx === null ? radiiOf(kind, tier) : radiiAt(idx)); if (!lines.length) return '';
  return `<div><h3>Reach</h3>${lines.map(l => `<div class="reach">${icon(l.icon as IconName, 16)} ${esc(l.text)}</div>`).join('')}<small class="muted">Drawn on the ground while it is selected or pointed at; ${keyNames('coverage')} shows every well and tower at once.</small></div>`;
}
// --- Hovering a resource's rate in the top bar: ring every building that makes (+) or uses (-) it ---
const hlState = new HighlightState(), goState = new HighlightState(), hlRings: SelectionMark[] = [], HL_MAX = 96;
let hlRes: number[] = [], hlSign = 0, hlPinUntil = 0, hlShown = 0;
const hlOn = () => hlState.active !== null || performance.now() < hlPinUntil;
/** `sign` 1 = what makes the resources, -1 = what uses them, 2 = both. */
function stockSummary(res: number[], sign: number) {
  const w = lv.world, flow = parseLedger(w.ledger_flat(), LEDGER_EXTRAS);
  const winter = w.season() === 3;
  const side = (sg: number) => mergeSources(res.map(r => addCatalogKinds(stockSources(flow, r, sg), defs, r, sg, winter)));
  const src = side(sign === 2 ? 1 : sign);
  if (sign === 2) { const b = side(-1); src.kinds.push(...b.kinds.filter(k => !src.kinds.some(x => x.kind === k.kind))); }
  const stocks = w.stocks(), afford = new Map<number, boolean>();
  const can = (kind: number, tier: number) => {
    const key = kind * 32 + tier; let ok = afford.get(key);
    if (ok === undefined) { const uc = upgrade_cost_flat(kind, tier + 1); ok = true; for (let i = 0; i < uc.length; i += 2) if (stocks[uc[i]] < uc[i + 1]) ok = false; afford.set(key, ok); }
    return ok;
  };
  const sums = summarize(w.buildings_flat(), src.kinds, k => ({ maxTier: defs[k].maxTier, jobs: defs[k].jobs }), can, (idx, kind) => {
    const d = defs[kind];
    if (!d.alternateRecipe && !d.winterRecipe) return true;
    const recipe = d.alternateRecipe && w.smoke_mode(idx) === 1 ? d.alternateRecipe : winter ? d.winterRecipe ?? d : d;
    const has = (side: [number, number][]) => side.some(([r]) => res.includes(r));
    return sign === 2 ? has(recipe.inputs) || has(recipe.outputs) : has(sign > 0 ? recipe.outputs : recipe.inputs);
  });
  return { src, sums };
}
function stockInfo(res: number[], sign: number): { kind: number; html: string }[] {
  if (!res.length || !lv) return [];
  const { src, sums } = stockSummary(res, sign), out: { kind: number; html: string }[] = [];
  for (const k of sums) out.push({ kind: k.kind, html: `${icon(KIND_ICON[k.kind] as IconName, 14)} ${esc(kindLine(defs[k.kind].name, k, sign))} <span class="muted">(${esc(tierText(k))})</span>` });
  for (const e of src.extras) { const x = EXTRA_INFO[e.key]; if (x) out.push({ kind: -1, html: `${icon(x.icon as IconName, 14)} ${esc(x.label)}: ${esc(fmtRate(sign * e.perDay))}` }); }
  return out;
}
/** Place a ring on every highlighted building (green: working; orange: held up; gold: can be upgraded now). Runs on hover and every few ticks, never per frame. */
function applyHighlight() {
  if (!hlOn() || !hlRes.length) { hlRings.forEach(r => (r.visible = false)); hlShown = 0; return; }
  const w = lv.world, f = w.buildings_flat(), { sums } = stockSummary(hlRes, hlSign), stocks = w.stocks();
  let n = 0;
  for (const k of sums) for (const i of k.idx) {
    if (n >= HL_MAX) break;
    if (hlState.active ? !hlState.ringed(i, selectedIdx) : i === selectedIdx) continue;   // the selected building keeps its own ring
    const o = i * STRIDE, tier = f[o + 1], status = f[o + 6], held = (defs[k.kind].jobs > 0 && f[o + 8] === 0) || status === ST_WAIT || status === ST_EXHAUSTED || status === ST_FULL || status === ST_RESERVE;
    let up = false; if (tier < defs[k.kind].maxTier) { const uc = upgrade_cost_flat(k.kind, tier + 1); up = true; for (let c = 0; c < uc.length; c += 2) if (stocks[uc[c]] < uc[c + 1]) up = false; }
    const r = hlRings[n] ?? (hlRings[n] = (() => { const m = new SelectionMark(terrain); scene.add(m); return m; })());
    r.set(f[o + 2], f[o + 3], footprint(f[o], tier) + 1.1, f[o], f[o + 5]);
    (r.material as THREE.MeshBasicMaterial).color.setHex(held ? 0xff6a3a : up ? 0xffffff : 0x9dffb0); r.visible = true; n++;
  }
  for (let i = n; i < hlRings.length; i++) hlRings[i].visible = false;
  hlShown = n;
}
function stockHover(res: number[], sign: number) {
  if (!sign || !res.length || !lv) { hlState.leave(); if (performance.now() >= hlPinUntil) { hlRes = []; hlSign = 0; } applyHighlight(); return; }
  hlRes = res; hlSign = sign; hlState.enter(res[0], sign); applyHighlight();
}
/** Look at the next building behind a rate (of one kind, or of any), selecting it; the rings stay lit for a few seconds when it was not a hover. */
function stockGo(res: number[], sign: number, kind?: number): boolean {
  const { sums } = stockSummary(res, sign), idx: number[] = [];
  for (const k of sums) if (kind === undefined || kind < 0 || k.kind === kind) idx.push(...k.idx);
  idx.sort((a, b) => a - b);
  goState.enter(res[0] * 1000 + (kind ?? -1) + 1, sign);
  const i = goState.next(idx); if (i < 0) return false;
  const f = lv.world.buildings_flat();
  rig.focus(f[i * STRIDE + 2], f[i * STRIDE + 3]);
  if (!hlState.active) { hlRes = res; hlSign = sign; hlPinUntil = performance.now() + 6000; }
  selectBuilding(i); applyHighlight();
  return true;
}

/** Buildings picked together (Shift+click, or "Select connected walls"): two or more switch the side pane to the group view. */
let multiSel: number[] = []; const multiRings: SelectionMark[] = [];
function setMulti(ids: number[]) {
  multiSel = ids;
  { const f = ids.length ? lv.world.buildings_flat() : null; multiAnchors = f ? ids.map(i => anchorOf(f, i, BUILDINGS)) : []; }
  while (multiRings.length < ids.length - 1) { const m = new SelectionMark(terrain, 0xffd34d); m.visible = false; scene.add(m); multiRings.push(m); }
  multiRings.forEach(m => { m.visible = false; });
}
function toggleMulti(i: number) {
  const base = multiSel.length ? multiSel : selectedIdx !== null ? [selectedIdx] : [];
  const next = base.includes(i) ? base.filter(k => k !== i) : [...base, i];
  if (next.length <= 1) { selectBuilding(next[0] ?? null); return; }
  showUpgradeOutline(false); setMulti(next); selectedIdx = next[0]; selAnchor = null; selectedRuin = null; selectKind(null); ui.showSelectedTab(); updateSelection();
}
function selectWallRun(i: number) {
  const run = connectedWalls(lv.world.buildings_flat(), i);
  if (run.length < 2) { selectBuilding(i); return; }
  showUpgradeOutline(false); setMulti(run); selectedIdx = run[0]; selAnchor = null; selectedRuin = null; selectKind(null); ui.showSelectedTab(); updateSelection();
  ui.toast(`${run.length} connected wall pieces selected.`, 'info');
}
/** The side pane for a group: how many, what they are, what upgrading them all costs, and who cannot be upgraded. */
const RAMPART_OPT = 4;
/** Why a garrison could not be changed, for a tower (archers) or a wall piece (crossbowmen), as a sentence. */
const garrisonError = (code: number, wall: boolean) => sentence(garrisonReason(code, wall, c => PLACE_ERRORS[c]));
/** What arming `n` archers with crossbows costs, as [resource, amount] pairs. */
const crossbowCost = (n: number) => crossbowCostOf(units[CROSSBOW_UNIT].cost, n);
/** A wall piece's crossbowmen: how many stand on it, room for more, and the buttons (a timber wall only says how to get them). */
function crossbowHtml(w: World, idx: number, tier: number, stocks: number[]): string {
  if (tier < 2) return `<div><h3>Crossbowmen</h3><p class="muted">Upgrade this piece to a stone wall to post crossbowmen on its walk.</p></div>`;
  const cap = w.garrison_cap(idx), cur = w.garrison_flat()[idx] ?? 0, avail = w.army()[1], one = crossbowCost(1), canArm = one.every(([r, n]) => stocks[r] >= n);
  return `<div><h3>Crossbowmen</h3><div class="stats"><div class="stat"><b>${cur} / ${cap}</b><span>${unitIcon(CROSSBOW_UNIT, 14)} on this piece</span></div><div class="stat"><b>${avail}</b><span>archers free in the barracks</span></div></div>
    <div class="cost">${ui.costHtml(one, stocks)} <span class="muted">a crossbow each</span></div>
    <div class="btnrow" style="flex-wrap:wrap"><button class="pbtn" data-act="gar+" ${cur >= cap || avail < 1 || !canArm ? 'disabled' : ''}>+ Crossbowman</button><button class="pbtn" data-act="gar-" ${cur < 1 ? 'disabled' : ''}>− Crossbowman</button><button class="pbtn" data-act="garfill" ${cur >= cap || avail < 1 || !canArm ? 'disabled' : ''}>Fill</button><button class="pbtn" data-act="garempty" ${cur < 1 ? 'disabled' : ''}>Empty</button></div>
    <p class="muted">An archer from the barracks takes a crossbow and stands on this piece's walk. Bolts are slow to load but go through mail and plate, so they are the answer to knights and armoured bosses. ${cap < 5 ? 'A rampart makes room for two more.' : ''} Emptying the piece sends them back as archers and the crossbows back to the stores.</p></div>`;
}
/** The stone wall pieces of the group that have no rampart yet (a rampart needs a wall of the third tier or better). */
const rampartable = (f: ArrayLike<number>) => multiSel.filter(i => f[i * STRIDE] === WALL_KIND && f[i * STRIDE + 1] >= 2 && ((lv.world.options_flat()[i] ?? 0) & (1 << RAMPART_OPT)) === 0);
/** In a group of wall pieces: make a rampart of every stone piece at once (each one an ordinary option command). */
function rampartHtml(f: ArrayLike<number>, stocks: number[]): string {
  const list = rampartable(f); if (!list.length) return '';
  const one = World.option_cost_for_flat(WALL_KIND, RAMPART_OPT), cost: [number, number][] = [];
  for (let i = 0; i < one.length; i += 2) cost.push([one[i], one[i + 1] * list.length]);
  const ok = cost.every(([r, n]) => stocks[r] >= n);
  return `<div><h3>Rampart for ${list.length} wall piece${list.length === 1 ? '' : 's'}</h3><p class="muted">A broad wall that rams and engines do 40% less to, with room for a crossbow or a gun on each piece.</p><div class="cost">${ui.costHtml(cost, stocks)}</div></div><button class="pbtn" data-act="multi:rampart" ${ok ? '' : 'disabled'}>${ok ? `Make a rampart of ${list.length}` : 'Not enough resources'}</button>`;
}
function multiRampart() {
  const w = lv.world; let done = 0;
  for (const i of rampartable(w.buildings_flat())) { if (w.set_option(i, RAMPART_OPT, true) === 0) { done++; commit({ op: 'option', idx: i, kind: RAMPART_OPT, x: 1 }); } else break; }
  if (done) { sound.upgrade(); ui.toast(`${done} wall piece${done === 1 ? '' : 's'} made into a rampart.`, 'good'); afterLocalChange(); } else { sound.error(); ui.toast('Nothing could be made into a rampart.', 'bad'); }
}
/** The wall tools (walldesign.ts): crossbowmen, raising a wall to stone, and the wall designer's brush. */
const wallTools = new WallDesigner({
  world: () => lv.world,
  commit: c => commit(c),
  changed: () => afterLocalChange(),
  settled: () => { updateHud(); updateSelection(); },
  fx: (kind, x, z, up) => placedFx(kind, x, z, up),
  sound: s => sound[s](),
  toast: (t, tone) => ui.toast(t, tone),
  hint: t => { if (t) { selectKind(null); ui.hint(t, true); } else ui.hint(null); },
  maxTier: k => defs[k].maxTier,
  upgradeCost: (k, t) => upgrade_cost_flat(k, t),
  optionBlock: (code, name) => optionBlockText(code, name),
  placeError: c => PLACE_ERRORS[c],
  nextFrame: f => requestAnimationFrame(() => f()),
}, (n, size) => icon(n as IconName, size), () => keyNames('cancel'));
const wallBrush = () => wallTools.brush;
/** The wall designer's stairs brush shows the flight it would build on the piece under the pointer (render/walls.ts `stairGhost`, the same steps the wall draws),
 *  green when a click builds it, red when it cannot (or, with Shift, when the click takes it away). Nothing over a piece that already has its stair. */
function stairHover(idx: number | null, undo: boolean) {
  const b = wallBrush();
  if (idx === null || b?.id !== 'stairs') { stairGhost?.clear(); return; }
  const st = wallTools.preview(idx, undo), boxes = lv.walls.stairGhost(idx);
  if (!st || !boxes || (st.act === 'skip' && st.why.startsWith('already'))) { stairGhost.clear(); return; }
  const ok = st.act === 'option' && st.on;
  stairGhost.set(`${idx}:${st.act}:${ok}:${lv.world.building_count()}:${lv.world.terrain_version()}`, boxes, ok);
}
/** What one dab of the brush costs, for the tip under the pointer ('' when it costs nothing or does nothing). */
function brushCostHtml(st: { act: string; bit?: number; on?: boolean; n?: number }, idx: number): string {
  const w = lv.world, stocks = Array.from(w.stocks()); let cost: [number, number][] = [];
  if (st.act === 'upgrade') cost = wallTools.raisePlan([idx]).total;
  else if (st.act === 'garrison' && (st.n ?? 0) > (w.garrison_flat()[idx] ?? 0)) cost = crossbowCost(1);
  else if (st.act === 'option' && st.on) { const oc = World.option_cost_for_flat(WALL_KIND, st.bit ?? 0); for (let i = 0; i < oc.length; i += 2) cost.push([oc[i], oc[i + 1]]); }
  return cost.length ? `<div class="cost">${ui.costHtml(cost, stocks)}</div>` : '';
}
/** In a group with wall or gate pieces below stone: raise all of them to stone in one go (round by round, so a short stock leaves the ring evenly built). */
function raiseHtml(stocks: number[]): string {
  const plan = wallTools.raisePlan(multiSel), behind = plan.pieces + plan.short.length; if (!behind) return '';
  if (!plan.steps.length) return `<div><h3>Raise the wall to stone</h3><p class="muted">${behind} piece${behind === 1 ? ' is' : 's are'} still of wood, but the stock cannot pay for the next tier of even one.</p></div>`;
  return `<div><h3>Raise the wall to stone</h3><p class="muted">${plan.pieces} of ${behind} timber piece${behind === 1 ? '' : 's'} become stone (${plan.steps.length} upgrade${plan.steps.length === 1 ? '' : 's'}).${plan.short.length ? ` ${plan.short.length} stop short: the stock runs out.` : ''}</p><div class="cost">${ui.costHtml(plan.total, stocks)}</div></div><button class="pbtn primary" data-act="multi:raise">Raise ${plan.pieces} to stone</button>`;
}
function multiPane() {
  const w = lv.world, f = w.buildings_flat(), stocks = Array.from(w.stocks());
  multiSel = multiSel.filter(i => i * STRIDE < f.length);
  if (multiSel.length < 2) { setMulti([]); return false; }
  const plan = planUpgrade(multiSel, f, k => defs[k].maxTier, upgrade_cost_flat, stocks);
  multiSel.forEach((i, n) => { const o = i * STRIDE, x = f[o + 2], z = f[o + 3], r = footprint(f[o], f[o + 1]) + 1.1; if (n === 0) selRing.set(x, z, r, f[o], f[o + 5]); else { const m = multiRings[n - 1]; m.visible = true; m.set(x, z, r, f[o], f[o + 5]); } });
  selRing.visible = true;
  const counts = new Map<number, number>(); for (const i of multiSel) counts.set(f[i * STRIDE], (counts.get(f[i * STRIDE]) ?? 0) + 1);
  const names = [...counts].map(([k, n]) => `${n} ${defs[k].name.toLowerCase()}`).join(', ');
  const notes = [plan.full.length ? `${plan.full.length} already fully upgraded.` : '', plan.poor.length ? `${plan.poor.length} cannot be paid for with the current stock.` : ''].filter(Boolean).join(' ');
  ui.setSelectedPane(`<div><div class="eyebrow">Selection</div><h2>${multiSel.length} buildings</h2><p class="muted">${names}</p></div>
    ${plan.go.length ? `<div><h3>Upgrade ${plan.go.length} of ${multiSel.length}</h3><div class="cost">${ui.costHtml(plan.total, stocks)}</div></div><button class="pbtn primary" data-act="multi:upgrade">Upgrade ${plan.go.length}</button>` : `<p><b>Nothing here can be upgraded right now.</b></p>`}
    ${notes ? `<p class="muted">${notes}</p>` : ''}
    ${raiseHtml(stocks)}
    ${rampartHtml(f, stocks)}
    <p class="muted">${isTouchDevice() ? 'With Select more on, a tap adds or removes a building.' : 'Shift+click adds or removes a building.'}</p>
    <div class="btnrow"><button class="pbtn" data-act="deselect">Clear selection</button></div>`, '');
  return true;
}
/** Upgrade every selected building that can be: one ordinary upgrade command each (the same ones a single click records), in index order, so replays agree. */
function multiUpgrade() {
  const w = lv.world, plan = planUpgrade(multiSel, w.buildings_flat(), k => defs[k].maxTier, upgrade_cost_flat, Array.from(w.stocks()));
  let done = 0, room = 0, busy = 0, poor = plan.poor.length; const fxAt: number[] = [];
  const codes = w.upgrade_batch(Uint32Array.from(plan.go));   // (the roads are rebuilt once, not after every building)
  for (const [n, i] of plan.go.entries()) {
    const code = codes[n] ?? -1;
    if (code === 0) { done++; commit({ op: 'upgrade', idx: i }); fxAt.push(i); } else if (code === -3) room++; else if (code === -104 || code === -14) busy++; else poor++;
  }
  const f = w.buildings_flat(); for (const i of fxAt.slice(0, 6)) placedFx(f[i * STRIDE], f[i * STRIDE + 2], f[i * STRIDE + 3], true);
  const skipped = [plan.full.length ? `${plan.full.length} already at the top` : '', room ? `${room} without room to grow` : '', busy ? `${busy} ${lv.world.battle_active() ? 'during the battle' : 'on fire'}` : '', poor ? `${poor} unaffordable` : ''].filter(Boolean);
  if (done) { sound.upgrade(); ui.toast(skipped.length ? `${done} of ${multiSel.length} upgraded; skipped: ${skipped.join(', ')}.` : `${done} buildings upgraded.`, skipped.length ? 'info' : 'good'); }
  else { sound.error(); ui.toast(`Nothing was upgraded (${skipped.join(', ') || 'nothing selected'}).`, 'bad'); }
  afterLocalChange(); updateSelection();
}

function selectBuilding(i: number | null) { setMulti([]); showUpgradeOutline(false); selectedIdx = i; selAnchor = null; if (i !== null) selectedPlace = null; covRefocus(); if (hlOn()) applyHighlight(); if (i !== null) { selectedRuin = null; selectKind(null); ui.showSelectedTab(); } updateSelection(); }

function selectRuin(i: number | null) { selectedRuin = i; ruinAnchor = null; if (i !== null) { selectedPlace = null; selectedIdx = null; selectKind(null); ui.showSelectedTab(); } updateSelection(); }

function demolitionTip(world: World, idx: number) {
  const refund = world.demolition_refund_flat(idx), materials: string[] = [];
  for (let i = 0; i < refund.length; i += 2) materials.push(`${refund[i + 1]} ${RES[refund[i]].name.toLowerCase()}`);
  return materials.length ? `Returns ${materials.join(', ')} to your stock.` : '0 materials recovered.';
}

let studies: Study[] | null = null;
/** From the Army tab: select the best library (its panel makes the studies). */
function openLibrary() {
  const f = lv.world.buildings_flat(); let at = -1;
  for (let i = 0; i * STRIDE < f.length; i++) if (f[i * STRIDE] === LIBRARY_KIND && (at < 0 || f[i * STRIDE + 1] > f[at * STRIDE + 1])) at = i;
  if (at < 0) { ui.toast('Build a Library first: every study is made there.', 'info'); return; }
  rig.focus(f[at * STRIDE + 2], f[at * STRIDE + 3]); selectBuilding(at);
}
/** The Library's panel: every study of the village, in two groups (the village's; the army's, the armoury's included), each with what it still needs. */
function libraryHtml(stocks: number[]): string {
  studies ??= JSON.parse(military_upgrades()) as Study[];
  const f = lv.world.buildings_flat(), best = (k: number) => { let t = -1; for (let i = 0; i < f.length; i += STRIDE) if (f[i] === k) t = Math.max(t, f[i + 1]); return t; };
  const st = { tech: lv.world.military_tech(), barracks: best(BARRACKS_KIND), library: best(LIBRARY_KIND), stocks };
  const row = (u: Study) => {
    const { done, lock } = studyLock(u, st, studies!);
    return `<div class="study${done ? ' done' : ''}"><b>${u.name}</b>${done ? ' <small>studied</small>' : ''}<p class="muted">${u.desc}</p>${done ? '' : `<div class="cost">${ui.costHtml(u.cost, stocks)}</div><button class="pbtn${lock ? '' : ' primary'}" data-act="research:${u.id}" ${lock ? 'disabled' : ''}>${lock || 'Study'}</button>`}</div>`;
  };
  const army = (u: Study) => u.id < 8 || ARMY_STUDIES.has(u.name), group = (title: string, list: Study[]) => list.length ? `<div class="act-sec"><h3>${title}</h3>${list.map(row).join('')}</div>` : '';
  return `<p class="muted">Every study of the village is made here, the armoury's too. A better library opens deeper ones.</p>`
    + group('For the village', studies.filter(u => !army(u))) + group('For the army', studies.filter(army));
}

/** The town hall's rule: decrees, title and charters, the focus, and the soldiers' pay (see realm.rs). */
function realmHtml(): string {
  const r = Array.from(lv.world.realm_flat()), [tax, rations, long, muster, title, renown, next, left, focus, focusDays, home, field, pay] = r, granted = r.slice(13);
  // the choice in force is pressed, not disabled: drawn disabled it was the palest button in its row and read as "dimmed" (audit 2026-12-09 G2); it has no action
  const pick = (act: number, cur: number, names: string[]) => `<div class="btnrow wrap">${names.map((n, v) => (v === cur ? `<button class="pbtn primary" aria-pressed="true">${n}</button>` : `<button class="pbtn" aria-pressed="false" data-act="realm:${act}:${v}">${n}</button>`)).join('')}</div>`;
  let h = `<div class="act-sec"><h3>Decrees</h3>`;
  h += `<p>Taxes <span class="muted">(low: half the gold, +6 happiness · high: half again, −8)</span></p>${pick(1, tax, ['Normal', 'Low', 'High'])}`;
  h += `<p>Rations <span class="muted">(lean: 80% food, −6, no births · generous: 120%, +4)</span></p>${pick(2, rations, ['Normal', 'Lean', 'Generous'])}`;
  h += `<p>Long hours <span class="muted">(workplaces +15%, −6 happiness)</span></p>${pick(3, long, ['Off', 'On'])}`;
  h += `<p>Muster <span class="muted">(twice the militia in a raid, workplaces −10%)</span></p>${pick(4, muster, ['Off', 'On'])}</div>`;
  h += manorCardHtml() + feudalRealmHtml();
  h += `<div class="act-sec"><h3>${TITLES[title]}</h3><p>Renown <b>${renown}</b>${next ? ` · ${TITLES[title + 1]} at ${next}` : ''}. Renown comes from your people, your hall, camps and lairs cleared, mineshafts held and years survived. Bandits raid a titled village harder.</p>`;
  if (granted.length) h += `<p>${granted.map(c => `<b>${CHARTERS[c].name}</b> (${CHARTERS[c].effect})`).join(' · ')}</p>`;
  if (left > 0) h += `<p>You may grant ${left} charter${left > 1 ? 's' : ''}:</p><div class="btnrow wrap">${CHARTERS.map((c, i) => granted.includes(i) ? '' : `<button class="pbtn" data-act="realm:5:${i}" title="${c.effect}">${c.name}</button>`).join('')}</div>`;
  h += `</div><div class="act-sec"><h3>Focus</h3><p>${focus ? `<b>${FOCI[focus].name}</b> for ${focusDays} more day${focusDays === 1 ? '' : 's'}: ${FOCI[focus].effect}.` : 'None now. Every twelve days your reeve proposes a few.'}</p></div>`;
  h += `<div class="act-sec"><h3>Soldiers' pay</h3><p>${resIcon(GOLD)} <b>${pay}</b> a day for ${home} at home and ${field} out (a coin a day for each soldier at home, two for each one out). When the chest cannot pay, a soldier deserts for every two coins owed (at most a tenth of the army a day).</p></div>`;
  return h + crownHtml();
}
/** The Crown's card (crown.rs): how the king sees the village and why, the tribute and the demand waiting, the licence to crenellate, soldiers on his campaign, and his market. */
const CROWN = -1;
const CROWN_TRIBUTE_GOODS = [10, 6, GOLD];   // grain, iron, coin
function crownHtml(): string {
  const w = lv.world, c = Array.from(w.crown_flat());
  const [op, , , , state, days, demand, , licence, price, unlicensed, eligible, title, serving, back, warnings, travel, next] = c;
  if (!realmOpen('crown') && state === 0 && demand < 0 && !w.crown_war_flat()[1]) return realmPreview('crown');
  const owed = c.slice(1, 4), nextT = c.slice(18, 21), out = c[21], home = c[22];
  const goods = (v: number[]) => v.map((n, i) => n > 0 ? `${resIcon(CROWN_TRIBUTE_GOODS[i])}${n}` : '').filter(Boolean).join(' ') || 'nothing';
  const f = Array.from(w.opinion_flat(CROWN)), why: string[] = [];
  for (let i = 0; i + 2 < f.length; i += 3) why.push(`${CROWN_REASONS[f[i]] ?? 'Other'} <b class="${f[i + 1] < 0 ? 'bad' : ''}">${f[i + 1] > 0 ? '+' : ''}${f[i + 1]}</b>${f[i + 2] ? ` <span class="muted">(${f[i + 2]} d)</span>` : ''}`);
  let h = `<div class="act-sec" id="crown-card"><h3>The Crown</h3><p>The king's opinion of you: <b class="${op < 0 ? 'bad' : ''}">${op}</b>${op <= -50 ? ' <b class="bad">(he deals with you in nothing but tribute)</b>' : ''}. ${why.join(' · ')}</p>`;
  h += `<p>${eligible > title ? `Your renown is enough for ${TITLES[title + 1]}: the Crown grants it when its opinion is 20 or more.` : 'Titles are granted by the Crown when your renown is enough and it thinks well of you (20).'}${warnings ? ` <b class="bad">Warned ${warnings}×.</b>` : ''}</p>`;
  h += `<p>Tribute: ${state === 0 ? `nothing owed. Next season (in ${next} day${next === 1 ? '' : 's'}): ${goods(nextT)}.` : `${goods(owed)} owed, ${state === 2 ? `<b class="bad">${days} day${days === 1 ? '' : 's'} overdue</b>` : `due in ${days} day${days === 1 ? '' : 's'}`}.`} Carts take about ${travel} day${travel === 1 ? '' : 's'} to the king.${out ? ` ${out} on the road.` : ''}${home ? ` ${home} coming back.` : ''}</p>`;
  if (state !== 0) h += `<div class="btnrow"><button class="pbtn primary" data-act="crown:tribute">Send the tribute</button></div>`;
  if (demand >= 0) h += `<p>Waiting: <b>${CHOICES[demand]?.title ?? 'a demand'}</b> (answer it in the decision box).</p>`;
  if (serving) h += `<p>${serving} soldier${serving === 1 ? '' : 's'} on the king's campaign, back in ${back} day${back === 1 ? '' : 's'}.</p>`;
  h += `<p>Licence to crenellate: ${licence ? '<b>held</b>.' : `none.${unlicensed ? ' <b class="bad">Your stone works stand without it: the Crown\'s suspicion grows 2 a day.</b>' : ' Stone walls above tier 1, stone towers and a keep want one (building without it angers the Crown).'}`}</p>`;
  if (!licence && realmOpen('crown')) h += `<div class="btnrow"><button class="pbtn" data-act="crown:licence" title="Cheaper the better the Crown thinks of you">Buy it (${resIcon(GOLD)}${price})</button></div>`;
  h += crownWarHtml();
  if (!realmOpen('crown')) return h + '</div>';
  // the market: what the Crown buys and sells today
  const m = Array.from(w.crown_market_flat()), rows: string[] = [];
  for (let i = 0; i + 7 < m.length; i += 8) {
    const [res, , , deals, pays, , asks, quota] = m.slice(i, i + 8), name = RES[res]?.name ?? '';
    if (deals === 1) rows.push(`<p>${resIcon(res)} ${name}: buys at ${(pays / 100).toFixed(2)} (${quota} more today) <button class="pbtn" data-act="crown:sell:${res}:${Math.min(quota, 50)}" ${quota > 0 ? '' : 'disabled'}>Sell ${Math.min(quota, 50)}</button>${!licence && quota > 0 ? ` <button class="pbtn" data-act="crown:lic:${res}:${Math.min(500, Math.ceil(price * 100 / Math.max(1, pays)))}" title="A cart of goods the Crown wants, worth the licence">Trade ${Math.min(500, Math.ceil(price * 100 / Math.max(1, pays)))} for the licence</button>` : ''}</p>`);
    else if (deals === 2) rows.push(`<p>${resIcon(res)} ${name}: sells at ${(asks / 100).toFixed(2)} (${quota} more today) <button class="pbtn" data-act="crown:buy:${res}:100" ${quota > 0 ? '' : 'disabled'}>Buy with ${resIcon(GOLD)}100</button></p>`);
  }
  h += `<h3>Trade with the Crown</h3><p class="muted">Carts are decided when they reach the king: he buys what he lacks and sells what he has to spare, a quota a day, and pays by return cart.</p>${rows.join('') || '<p class="muted">The king neither buys nor sells today.</p>'}</div>`;
  return h;
}
/** A cart to the Crown (`crown` op, kind 1): what crown_trade returned, told to the player. */
function crownCart(res: number, amount: number, want: number): boolean {
  const code = lv.world.crown_trade(res, amount, want, 0, 0);
  if (code === 0) { commit({ op: 'crown', kind: 1, idx: res, x: amount, y: want, rot: 0, ax: 0 }); afterLocalChange(); return true; }
  ui.toast(code === -2 ? `Not enough ${RES[res & 63]?.name.toLowerCase() ?? 'goods'} in store.` : code === -4 ? 'Every cart is on the road: wait for one to come back, or upgrade the embassy.' : code === -7 ? 'Such a cart has just set out.' : 'That cart cannot go to the Crown.', 'bad');
  return false;
}
/** What a house needs to be content and to grow (see realm.rs). */
function houseNeedsHtml(tier: number): string {
  const n = Array.from(lv.world.house_needs()), names = ['A second food besides grain (bread, fish or meat)', 'A market', 'A chapel', 'Tools in store', 'A well'];
  const rows = names.map((name, i) => ({ name, from: n[i], have: n[5 + i] > 0 })).filter(x => x.from <= tier + 1);
  if (!rows.length) return '';
  return `<div><h3>Needs</h3>${rows.map(x => `<p>${x.have ? '<b>Met:</b>' : '<b class="bad">Missing:</b>'} ${x.name}${x.from > tier ? ' <span class="muted">(to grow)</span>' : ''}</p>`).join('')}<p class="muted">Unmet needs cost happiness; a house grows only when the needs of its next tier are met.</p></div>`;
}

function productionProblemsHtml(idx: number): string {
  const w = lv.world, f = w.buildings_flat(), kind = f[idx * 10], status = f[idx * 10 + 6];
  if (!defs[kind]?.cycle) return '';
  const problems = parseProductionProblems(w.production_problems_flat(idx));
  if (!problems.length) return status === 1 || status === 8 ? '<p class="muted">Inputs ready. Production resumes on the next cycle.</p>' : '';
  const present = new Set<number>();
  for (let i = 0; i < f.length; i += 10) present.add(f[i]);
  const lines = problems.map(p => {
    const text = productionProblemText(p, RES[p.resource]?.name.toLowerCase());
    const buttons: string[] = [];
    if (p.reason === 1 || p.reason === 2) {
      const suppliers = defs.filter(d => [...d.outputs, ...(d.alternateRecipe?.outputs ?? [])].some(([r]) => r === p.resource));
      for (const d of suppliers) {
        const exists = present.has(d.id);
        buttons.push(`<button class="pbtn" data-act="supply:${p.resource}:${d.id}">${exists ? 'Show' : 'Build'} ${esc(d.name)}</button>`);
      }
      if (p.reason === 2) buttons.push('<button class="pbtn" data-act="supply:reserves">Adjust reserves</button>');
    }
    if (p.reason === 3) buttons.push(`<button class="pbtn" data-act="supply:storage:${p.resource}">Show ${esc(RES[p.resource].name.toLowerCase())} use</button><button class="pbtn" data-act="supply:-1:25">Build Storehouse</button>`);
    if (p.reason === 4 || p.reason === 5) buttons.push('<button class="pbtn" data-act="wk:overview">Work overview</button>');
    return `<p>${esc(text)}</p>${buttons.length ? `<div class="btnrow wrap">${buttons.join('')}</div>` : ''}`;
  });
  return `<div class="production-problem"><h3>${status === 0 ? 'Next production batch' : 'Production'}</h3>${lines.join('')}</div>`;
}

/** Keep the selection on what was selected: a building that burned down, or a ruin that was rebuilt, shifts the lists, and the indices kept here would name its neighbour. */
function keepSelection(w: World) {
  if (selectedIdx !== null || multiSel.length) {
    const f = w.buildings_flat();
    if (selectedIdx !== null) { if (selAnchor) selectedIdx = relocate(f, selectedIdx, selAnchor, BUILDINGS); selAnchor = selectedIdx === null ? null : anchorOf(f, selectedIdx, BUILDINGS); }
    if (multiSel.length) {
      const next: number[] = [];
      multiSel.forEach((i, k) => { const a = multiAnchors[k]; const j = a ? relocate(f, i, a, BUILDINGS) : i; if (j !== null) next.push(j); });
      if (next.length !== multiSel.length || next.some((j, k) => j !== multiSel[k])) setMulti(next.length >= 2 ? next : []);
    }
  }
  if (selectedRuin !== null) {
    const ru = w.ruins_flat();
    if (ruinAnchor) selectedRuin = relocate(ru, selectedRuin, ruinAnchor, RUINS);
    ruinAnchor = selectedRuin === null ? null : anchorOf(ru, selectedRuin, RUINS);
  }
}
function updateSelection() {
  const w = lv.world;
  keepSelection(w);
  if (selectedPlace !== null) {   // a wild place: what it is, what it holds, and the armies that could go in
    const p = placeInfo(selectedPlace.x, selectedPlace.z);
    if (!p) { selectedPlace = null; selRing.visible = false; ui.setSelectedPane(null); return; }
    selRing.visible = true; selRing.set(p.x, p.z, PLACE_RADIUS[p.kind]);
    ui.setSelectedPane(placePane(p));
    return;
  }
  if (selectedRuin !== null) {   // a ruined building: offer to rebuild it
    const ru = w.ruins_flat();
    if (selectedRuin * 6 >= ru.length) { selectedRuin = null; selRing.visible = false; ui.setSelectedPane(null); return; }
    const o = selectedRuin * 6, x = ru[o], z = ru[o + 1], kind = ru[o + 3], tier = ru[o + 4], cc = w.rebuild_cost_of(selectedRuin), cost: [number, number][] = [], stocks = Array.from(w.stocks());
    for (let i = 0; i < cc.length; i += 2) cost.push([cc[i], cc[i + 1]]);
    const fighting = w.battle_active(), ok = !fighting && cost.every(([r, n]) => stocks[r] >= n);
    selRing.visible = true; selRing.set(x, z, ru[o + 2] + 1.1);
    ui.setSelectedPane(`<div><div class="eyebrow">Ruins</div><h2>${tierName(kind, tier)}</h2><p class="muted">${defs[kind].name} — burnt or smashed down</p></div><p>Rebuild it as it was, for less than a new one.</p>
      <div><h3>Rebuild cost</h3><div class="cost">${ui.costHtml(cost, stocks)}</div></div>
      <button class="pbtn primary" data-act="rebuild" ${ok ? '' : 'disabled'}>${ok ? 'Rebuild' : fighting ? PLACE_ERRORS[-104] : 'Not enough resources'}</button>
      <p class="muted">A Builders' Yard will rebuild ruins and mend damaged buildings on its own while you have the materials.</p>`);
    return;
  }
  if (multiSel.length >= 2 && multiPane()) return;
  if (selectedIdx === null || selectedIdx >= w.building_count()) { selectedIdx = null; selRing.visible = false; ui.setSelectedPane(null); return; }
  const f = w.buildings_flat(), o = selectedIdx * 10, hp = w.building_health();
  const kind = f[o], tier = f[o + 1], x = f[o + 2], z = f[o + 3], status = f[o + 6], pct = f[o + 7];
  const d = defs[kind];
  const smokeMode = kind === 42 ? w.smoke_mode(selectedIdx) : -1;
  const recipe = smokeMode === 1 ? d.alternateRecipe ?? d : w.season() === 3 ? d.winterRecipe ?? d : d;
  selRing.visible = true; selRing.set(x, z, footprint(kind, tier) + 1.1, kind, f[o + 5]);
  const stocks = Array.from(w.stocks());
  const io = (a: [number, number][]) => a.map(([r, n]) => `${resIcon(r)} ${n} ${RES[r].name}`).join(', ');
  const health = hp[selectedIdx * 3] / hp[selectedIdx * 3 + 1], burning = hp[selectedIdx * 3 + 2] > 0;
  let html = `<div><div class="eyebrow">${CATS[d.cat].name} · Tier ${tier + 1} of ${d.maxTier + 1}</div><h2>${tierName(kind, tier)}</h2><p class="muted">${d.name}</p></div><p>${d.desc}</p>`;
  html += `<div><div class="eyebrow">${burning ? `${icon('fire', 16)} On fire!` : 'Condition'} · <b>${Math.ceil(hp[selectedIdx * 3])} / ${Math.round(hp[selectedIdx * 3 + 1])} hp</b></div><div class="bar ${health < 0.4 || burning ? 'red' : ''}"><i style="width:${Math.round(health * 100)}%"></i></div></div>`;
  html += reachHtml(kind, tier, selectedIdx);
  html += productionProblemsHtml(selectedIdx);
  if (kind === 15) html += realmHtml();
  if (kind === 27) html += manorCardHtml();
  if (kind === LIBRARY_KIND) html += libraryHtml(stocks);
  if (kind === 0) html += houseNeedsHtml(tier);
  let repairHtml = '';   // damaged: offer repairs (shown with the other actions, below what the building does)
  if (health < 0.995 && !burning) {
    const rc = w.repair_cost(selectedIdx), rcost: [number, number][] = []; for (let i = 0; i < rc.length; i += 2) rcost.push([rc[i], rc[i + 1]]);
    const fighting = w.battle_active(), rok = !fighting && rcost.every(([r, n]) => stocks[r] >= n);
    repairHtml = `<div class="act-sec"><h3>Repair</h3><div class="cost">${ui.costHtml(rcost, stocks)}</div></div><button class="pbtn primary" data-act="repair" ${rok ? '' : 'disabled'}>${rok ? 'Repair' : fighting ? PLACE_ERRORS[-104] : 'Not enough resources'}</button></div>`;
  }
  if (kind === 49) { html += embassyHtml(selectedIdx, tier, stocks) + (repairHtml ? `<div class="actbar">${repairHtml}</div>` : ''); ui.setSelectedPane(html, demolitionTip(w, selectedIdx)); return; }
  if (kind === 3 || kind === 26) {   // towers and keeps need archers stationed inside to defend
    const cap = w.garrison_cap(selectedIdx), cur = w.garrison_flat()[selectedIdx] ?? 0, avail = w.army()[1];
    html += `<div><h3>Garrison</h3><div class="stats"><div class="stat"><b>${cur} / ${cap}</b><span>archers inside</span></div><div class="stat"><b>${avail}</b><span>archers free in the barracks</span></div></div>
      <div class="btnrow" style="flex-wrap:wrap"><button class="pbtn" data-act="gar+" ${cur >= cap || avail < 1 ? 'disabled' : ''}>+ Archer</button><button class="pbtn" data-act="gar-" ${cur < 1 ? 'disabled' : ''}>− Archer</button><button class="pbtn" data-act="garfill" ${cur >= cap || avail < 1 ? 'disabled' : ''}>Fill</button><button class="pbtn" data-act="garempty" ${cur < 1 ? 'disabled' : ''}>Empty</button></div>
      <p class="muted">${cur === 0 ? 'The tower is empty — it only defends once you station archers in it. Train archers at a barracks.' : 'Archers fire from the walkway at the top. They come from the barracks and go back when you empty the tower.'}</p></div>`;
  }
  if (kind === WALL_KIND) html += crossbowHtml(w, selectedIdx, tier, stocks);
  if (kind === 28) { const mg = w.market_goods(); if (mg.length) html += ui.marketHtml(mg, stocks, Number(w.tick()), DAY_TICKS, w.storage_limit()); }
  if (kind === 38) { const sp = w.bridge_spans_flat(); for (let i = 0; i + 9 < sp.length; i += 10) if (sp[i] === selectedIdx) html += `<p class="muted">${sp[i + 4].toFixed(0)} units long. A footbridge spans up to 14 units of water, a timber bridge 22, a stone bridge 34 and a great bridge 50. Supports stand in the middle wherever the water is wide.</p>`; }
  if (kind === 23) {
    const up = drawnUp(status, w.battle_active());
    const state = up ? (status === DB_UP ? 'Raised' : 'Raised for the raid')
      : status === DB_MANUAL_DOWN ? 'Lowered by your order' : isLent(status) ? 'Lowered for the army' : 'Lowered';
    html += `<div><h3>Drawbridge</h3><div class="stats"><div class="stat"><b>${state}</b><span>State</span></div></div>
      <div class="btnrow"><button class="pbtn primary" data-act="bridge">${up ? 'Lower the drawbridge' : 'Raise the drawbridge'}</button></div>
      <p class="muted">A raid raises the drawbridge automatically. If you lower it yourself, it stays down until you raise it or another raid begins.</p></div>`;
  }
  if (kind === 22) {
    if (tier >= 2) {
      const shut = f[o + 6] === 5, inBattle = lv.world.battle_active();
      html += `<div><h3>Gate doors</h3><div class="stats"><div class="stat"><b>${shut || inBattle ? 'Shut' : 'Open'}</b><span>State</span></div></div>
        <div class="btnrow"><button class="pbtn primary" data-act="gate">${shut ? 'Open the gate' : 'Close the gate'}</button></div>
        <p class="muted">${shut ? 'Barred: nobody marches through, your own armies included.' : 'People and armies pass freely.'} The doors shut by themselves when raiders attack, and open again afterwards (unless you closed them).</p></div>`;
    } else html += `<p class="muted">A wooden gate has no doors. Upgrade it to a stone gatehouse to get doors that can be closed.</p>`;
  }
  if (kind === 1) {   // soil: sowing wears it down, a resting field recovers
    const fi = w.field_info(selectedIdx);
    if (fi.length) {
      const soil = Math.round(fi[0] / 100), mode = fi[1], resting = fi[2] === 1;
      html += `<div><h3>The field</h3><div class="eyebrow">Soil ${soil}% rich · ${resting ? 'resting' : 'sown'}</div><div class="bar ${soil < 50 ? 'red' : ''}" title="Harvest at this soil: ${50 + Math.round(soil / 2)}% of a rich field. A resting field recovers${w.season() === 3 ? ' twice as fast in this winter frost' : ', twice as fast in winter'}."><i style="width:${soil}%"></i></div>
        <div class="btnrow" style="flex-wrap:wrap">${[['Always sow', 0], ['Fallow', 1], ['Rotate', 2]].map(([t, m]) => `<button class="pbtn ${mode === m ? 'on' : ''}" data-act="field:${m}">${mode === m ? '● ' : ''}${t}</button>`).join('')}</div>
        <p class="muted">Sowing every season wears the soil down and the harvest shrinks (to half at worst). A fallow field makes no grain but recovers, twice as fast in winter. <b>Rotate</b> rests the field by itself when the soil is worn and sows it again when it is restored.${soil < 60 && mode === 0 ? ' <b>This soil is tired: try rotating.</b>' : ''}</p></div>`;
    }
  }
  if (smokeMode >= 0) {
    const meat = smokeMode === 1;
    html += `<div><h3>${meat ? 'Smoking meat' : 'Smoking fish'}</h3><div class="btnrow" style="flex-wrap:wrap">${['Fish', 'Meat'].map((label, mode) => `<button class="pbtn ${smokeMode === mode ? 'on' : ''}" data-act="field:${mode}" aria-pressed="${smokeMode === mode}">${label}</button>`).join('')}</div>
      <p class="muted">${meat ? 'Uses wood to smoke meat from pigsties, pastures and hunting lodges.' : 'Turns raw fish from the Fishing Hut into smoked fish using wood.'}</p></div>`;
  }
  if (isLivestockPen(kind)) html += `<div class="btnrow"><button class="pbtn" data-act="people:work">${icon('pop', 16)} ${kind === PIGSTY ? 'Find pig keepers' : 'Find herders'}</button></div>`;
  if (kind === 48) html += `<div class="btnrow" style="flex-wrap:wrap"><button class="pbtn" data-act="zone">Plant zone…</button><button class="pbtn" data-act="zone:reset">Plant round the hut</button></div><p class="muted">Plants two young trees every cycle within 10 of the chosen spot (by default round the hut). Trees take a day and a half to grow, then count as forest for woodcutters and hunters. A woodcutter fells grown planted trees before wild ones.</p>`;
  if (kind === 20) html += `<p class="muted">Sends builders to damaged buildings and ruins within 70 units, using your stores. Higher tiers work faster.</p>`;
  if (d.jobs > 0) html += workersHtml(selectedIdx);
  if (d.cycle) {
    html += `<div class="stats"><div class="stat"><b>${STATUS[status]}</b><span>Status</span></div><div class="stat"><b>${icon('worker', 20)} ${f[o + 8]} / ${d.jobs * (tier + 1)}</b><span>Workers</span></div></div>
      <div><div class="eyebrow">Production cycle</div><div class="bar"><i style="width:${pct}%"></i></div></div>${depositHtml(selectedIdx)}
${perDayHtml(d, tier, recipe, Array.from(w.work_pace(selectedIdx)))}`;
  } else if (d.housing) html += `<div class="stats"><div class="stat"><b>${icon('house', 20)} ${f[o + 9]} / ${beds_of(kind, tier)}</b><span>Residents</span></div></div><p class="muted">Residents walk the village paths to their workplaces each day.</p>`;
  if (kind === 15) html += `<p class="muted">Raises storage to ${600 + 200 * tier} per resource and expands your border.</p><h3>Diplomacy</h3><p class="muted">Envoys, treaties, trade and war are handled from the town hall.</p><button class="pbtn primary" data-act="diplomacy">Open diplomacy</button>`;
  if (kind === 15) html += kingdomRoadsHtml(stocks);
  if (kind === 47) {
    const equipped = ((w.options_flat()[selectedIdx] ?? 0) & 1) !== 0;
    html += `<p>${burning ? 'The stable is burning: its horses give no bonus until the fire is out.' : 'Its upgrades are the village\'s horses: each counts once, however many stables you build.'}${equipped && !burning ? ' Caravan horses ready: newly dispatched caravans travel twice as fast.' : ''} Loading a caravan takes 60 seconds.</p>
      <div class="stats"><div class="stat"><b>${w.caravan_speed_percent()}%</b><span>Caravans</span></div><div class="stat"><b>${w.journey_speed_percent(3)}%</b><span>Riders</span></div><div class="stat"><b>${w.cavalry_speed_percent()}%</b><span>Knights</span></div></div>`;
  }
  if (kind === 19) {   // the lord who leads the defence
    const h = w.hero_flat();
    html += h.length ? `<div><h3>${w.hero_name()}</h3><div class="stats"><div class="stat"><b>Level ${h[1]}</b><span>lord</span></div><div class="stat"><b>${h[2]}${h[3] ? ' / ' + h[3] : ''}</b><span>experience</span></div></div><p class="muted">Defenders hit harder and break less easily under a lord. He learns with every defence won, and may fall in a defeat.</p></div>`
      : `<div><h3>A lord to lead you</h3><p class="muted">A lord or lady in command makes every defender hit harder and keeps them from breaking. 150 coins.</p></div><button class="pbtn primary" data-act="hero" ${stocks[8] >= 150 ? '' : 'disabled'}>Take a lord into service</button>`;
  }
  if (kind === 19) html += rallyHtml(0);
  if (kind === 15 && tier >= 3) html += rallyHtml(1);
  if (kind === 19) html += `<p class="muted">Tier ${tier + 1}: ${['spearmen and archers', '+ swordsmen', '+ knights', '+ catapults'][tier]}. Open the Army tab to recruit.</p>`;
  if (kind === 2 || kind === 21 || kind === 22) {
    const run = kind === 21 ? [] : connectedWalls(f, selectedIdx), low = run.length ? wallTools.raisePlan(run) : null;
    html += `<div class="btnrow"><button class="pbtn" data-act="selwalls">Select connected walls</button>${kind !== 21 ? '<button class="pbtn" data-act="wallbrush" title="Paint stairs, ramparts, crossbowmen and more straight onto the wall">Wall designer</button>' : ''}${low && low.steps.length ? `<button class="pbtn" data-act="raisewall" title="${low.pieces} timber piece${low.pieces === 1 ? '' : 's'} of this wall become stone">Raise the whole wall to stone</button>` : ''}</div>`;
  }
  if (kind === 37) { html += roadPanelHtml(selectedIdx, tier, stocks) + (repairHtml ? `<div class="actbar">${repairHtml}</div>` : ''); ui.setSelectedPane(html, demolitionTip(w, selectedIdx)); return; }
  if (d.cycle && (w.road_access_flat()[selectedIdx] ?? 1) === 0) html += `<p class="muted road-warn">${icon('road', 16)} No road to the castle: this workplace works at half pace. Lay a road from its ring to the castle.</p>`;
  if (tier < defs[kind].maxTier) {
    const uc = upgrade_cost_flat(kind, tier + 1), cost: [number, number][] = []; for (let i = 0; i < uc.length; i += 2) cost.push([uc[i], uc[i + 1]]);
    const ok = cost.every(([r, n]) => stocks[r] >= n);
    html += `<div class="actbar">${repairHtml}<div class="act-sec"><h3>Upgrade to ${tierName(kind, tier + 1)}</h3><div class="cost">${ui.costHtml(cost, stocks)}</div>${upgradeGainsHtml(kind, tier, hp[selectedIdx * 3 + 1], recipe, w.work_speed(selectedIdx))}<button class="pbtn primary" data-act="upgrade" ${ok ? '' : 'disabled'}>${ok ? 'Upgrade' : 'Not enough resources'}</button></div></div>`;
  } else html += `<div class="actbar">${repairHtml}<p><b>Fully upgraded.</b></p></div>`;
  html += optionsHtml(selectedIdx, kind, tier, stocks, kind === 47 ? 'Upgrades' : 'Design options');
  ui.setSelectedPane(html, kind !== 15 ? demolitionTip(w, selectedIdx) : '');
}

/** What pressing Upgrade on a building would change: each line is "what: now → after", so the player knows exactly what the cost buys. Mirrors the tier rules of the core (see `staffing`, `max_hp`, `storage_cap`). */
function upgradeGainsHtml(kind: number, tier: number, maxHp: number, recipe: { inputs: [number, number][]; outputs: [number, number][] }, speed = 100): string {
  const d = defs[kind], t1 = tier + 1;
  const rows: [string, string, string][] = [];
  const io = (a: [number, number][]) => a.map(([r, n]) => `${resIcon(r)} ${n}`).join(' ');
  const hp1 = maxHp * (1 + 0.8 * t1) / (1 + 0.8 * tier);
  rows.push(['Health', `${Math.round(maxHp)}`, `${Math.round(hp1)}`]);
  if (d.cycle && recipe.outputs.length) {
    rows.push(['Makes per day', io(perDay(d, recipe.outputs, tier, speed)), io(perDay(d, recipe.outputs, t1, speed))]);
    if (recipe.inputs.length) rows.push(['Uses per day', io(perDay(d, recipe.inputs, tier, speed)), io(perDay(d, recipe.inputs, t1, speed))]);
  }
  if (d.jobs > 0) rows.push(['Workers', `${d.jobs * (tier + 1)}`, `${d.jobs * (tier + 2)}`]);
  if (d.cycle && d.jobs > 0) rows.push(['Work done per worker', `${Math.round(tier_pace_of(tier) / (tier + 1))}%`, `${Math.round(tier_pace_of(t1) / (t1 + 1))}%`]);
  if (d.housing > 0) rows.push(['Housing', `${beds_of(kind, tier)} people`, `${beds_of(kind, t1)} people`]);
  { const am = amenityOf(kind); if (am) rows.push(['Serves', `${am.serves * (tier + 1)} villagers`, `${am.serves * (t1 + 1)} villagers`]); }
  if (d.name === 'Fire Station') { const a = station_of(tier), b = station_of(t1); rows.push(['Firefighters', `${a[0]}`, `${b[0]}`], ['Reach', `${a[1]}`, `${b[1]}`]); }
  if (d.name === 'Forester') rows.push(['Planting zone', `${forester_zone_of(tier)} wide`, `${forester_zone_of(t1)} wide`], ['Cycles per day', `${Math.round(240 / d.cycle * tier_pace_of(tier) / 100)}`, `${Math.round(240 / d.cycle * tier_pace_of(t1) / 100)}`]);
  if (kind === 15) {
    rows.push(['Storage per resource', `${600 + 200 * tier}`, `${600 + 200 * t1}`]);
    rows.push(['Guards', `${2 * (tier + 1)}`, `${2 * (tier + 2)}`]);
  }
  if (d.name === 'Storehouse') rows.push(['Storage per resource', `+${250 * (tier + 1)}`, `+${250 * (tier + 2)}`]);
  if (kind === 3) rows.push(['Garrison', `${2 * (tier + 1) + 2}`, `${2 * (tier + 2) + 2}`]);
  if (kind === 26) rows.push(['Garrison', `${4 * (tier + 1) + 4}`, `${4 * (tier + 2) + 4}`]);
  if (d.name === 'Chapel') rows.push(['Burial plots', `${6 * (tier + 1)}`, `${6 * (tier + 2)}`]);
  if (d.name === 'Graveyard') rows.push(['Burial plots', `${20 * (tier + 1)}`, `${20 * (tier + 2)}`]);
  if (d.name === 'Infirmary') rows.push(['Beds', `${4 * (tier + 1)}`, `${4 * (tier + 2)}`]);
  if (kind === 19) rows.push(['Trains', ['spearmen, archers', '+ swordsmen', '+ knights', '+ catapults'][tier], ['+ swordsmen', '+ knights', '+ catapults', ''][tier]]);
  if (d.name === 'Gate' && tier === 1) rows.push(['Gate', 'open', 'can be shut against raiders']);
  const fp0 = footprint(kind, tier), fp1 = footprint(kind, t1);
  if (fp1 > fp0 + 0.05) rows.push(['Room it takes', `${fp0.toFixed(1)}`, `${fp1.toFixed(1)}`]);
  const fl0 = flammability_of(kind, tier), fl1 = flammability_of(kind, t1);
  if (fl1 < fl0 - 0.005) rows.push(['Fire risk', `${Math.round(fl0 * 100)}%`, `${Math.round(fl1 * 100)}%`]);
  return `<div class="upgain"><div class="eyebrow">After the upgrade</div><table class="gains">${rows.map(([k, a, b]) => `<tr><td>${k}</td><td>${a}</td><td>→</td><td><b>${b}</b></td></tr>`).join('')}</table></div>`;
}

/** The castle's road works: every road of the kingdom at once. The surfaces and designs of all the village's roads in numbers, and what it costs to resurface or style them all. */
function kingdomRoadsHtml(stocks: number[]): string {
  const sum = Array.from(lv.world.road_summary_flat()), total = sum[9];
  if (!total) return `<div><h3>Roads</h3><p class="muted">No roads yet. Lay roads from the castle to your workplaces: a workplace with no road to the castle works at half pace, and roads can be resurfaced here, all at once.</p></div>`;
  const names = ['dirt', 'gravel', 'cobbles', 'flagstones'], stat = (n: number | string, label: string) => `<div class="stat"><b>${n}</b><span>${label}</span></div>`;
  let html = `<div><h3>Roads of the kingdom</h3><div class="stats">${stat(total, 'road pieces')}${stat(sum[8] === total ? 'all' : `${sum[8]} / ${total}`, 'reach the castle')}</div>`;
  html += `<p class="muted">${names.map((nm, t) => sum[t] ? `${sum[t]} ${nm}` : '').filter(Boolean).join(' · ')}. Each better surface is walked 8% faster, by villagers and armies alike.</p>`;
  const bf = lv.world.buildings_flat(), tiers: number[] = []; for (let i = 0; i < bf.length; i += 10) if (bf[i] === 37) tiers.push(bf[i + 1]);
  const low = Math.min(...tiers);
  for (let target = low + 1; target <= 3; target++) {
    const cost = new Map<number, number>();
    for (const t of tiers) if (t < target) { const c = road_resurface_cost_flat(t, target); for (let i = 0; i < c.length; i += 2) cost.set(c[i], (cost.get(c[i]) ?? 0) + c[i + 1]); }
    const list: [number, number][] = [...cost.entries()], ok = list.every(([r, n]) => stocks[r] >= n);
    html += `<div class="roadrow"><div class="cost">${ui.costHtml(list, stocks)}</div><button class="pbtn primary" data-act="roads:up:${target}" ${ok ? '' : 'disabled'}>Resurface every road as ${names[target]}</button></div>`;
  }
  const opts = defs[37].opts ?? [], oc = World.option_cost_flat(37);
  html += `<h3>Design, along every road</h3><div class="optlist">` + opts.map((op, i) => {
    const have = sum[4 + i], all = have >= total, eligible = tiers.filter(t => t >= op.t).length;
    const cost: [number, number][] = []; for (let k = 0; k < oc.length; k += 2) cost.push([oc[k], oc[k + 1] * Math.max(1, eligible - have)]);
    const afford = cost.every(([r, n]) => stocks[r] >= n), locked = eligible === 0;
    return `<button class="pbtn opt ${all ? 'on' : ''}" data-act="roads:opt:${i}" ${locked || (!all && !afford && have === 0) ? 'disabled' : ''} title="${op.d}"><span>${icon(have ? 'check' : 'cross', 13, { mono: true })} <b>${op.n}</b></span><small>${locked ? `needs ${esc(tierName(37, op.t).toLowerCase())}` : all ? `on every road — click to remove` : `${have}/${total} roads · ${ui.costHtml(cost, stocks)}`}</small></button>`;
  }).join('') + `</div></div>`;
  return html;
}

/** The panel of a road piece: the stretch it belongs to, whether it reaches the castle, its surface (upgraded along the whole stretch) and its design (trees, hedges, benches, lanterns). */
function roadPanelHtml(idx: number, tier: number, stocks: number[]): string {
  const w = lv.world, stretch = Array.from(w.road_stretch(idx)), n = Math.max(1, stretch.length), bf = w.buildings_flat();
  const tiers = stretch.map(i => bf[i * 10 + 1]), low = Math.min(...tiers), joined = (w.road_joined_flat()[idx] ?? 0) === 1;
  let html = `<div class="stats"><div class="stat"><b>${n}</b><span>pieces in this stretch</span></div><div class="stat"><b>${joined ? 'Yes' : 'No'}</b><span>reaches the castle</span></div></div>`;
  if (!joined) html += `<p class="muted road-warn">${icon('road', 16)} This road is not joined to the castle. Workplaces on it work at half pace until a road runs on to the castle's own node.</p>`;
  if (low !== tier) html += `<p class="muted">Part of this stretch is still ${esc(tierName(37, low).toLowerCase())}.</p>`;
  if (tier < defs[37].maxTier) {
    const sum = new Map<number, number>(), cost: [number, number][] = [];
    for (const t of tiers) if (t < tier + 1) { const c = road_resurface_cost_flat(t, tier + 1); for (let i = 0; i < c.length; i += 2) sum.set(c[i], (sum.get(c[i]) ?? 0) + c[i + 1]); }
    for (const e of sum) cost.push(e);
    const ok = cost.every(([r, c]) => stocks[r] >= c);
    html += `<div><h3>Resurface as ${esc(tierName(37, tier + 1).toLowerCase())}</h3><div class="cost">${ui.costHtml(cost, stocks)}</div></div><button class="pbtn primary" data-act="upgrade" ${ok ? '' : 'disabled'}>${ok ? 'Resurface the stretch' : 'Not enough resources'}</button>`;
  } else html += `<p><b>Flagstones: the finest road there is.</b></p>`;
  const opts = defs[37].opts ?? [], have = w.options_flat()[idx] ?? 0, oc = World.option_cost_flat(37), ocost: [number, number][] = [];
  for (let i = 0; i < oc.length; i += 2) ocost.push([oc[i], oc[i + 1] * n]);
  const afford = ocost.every(([r, c]) => stocks[r] >= c);
  html += `<div><h3>Design</h3><div class="optlist">` + opts.map((op, i) => {
    const on = (have & (1 << i)) !== 0, locked = low < op.t;
    return `<button class="pbtn opt ${on ? 'on' : ''}" data-act="opt:${i}" ${locked || (!on && !afford) ? 'disabled' : ''} title="${op.d}"><span>${icon(on ? 'check' : 'cross', 13, { mono: true })} <b>${op.n}</b></span><small>${locked ? `needs ${esc(tierName(37, op.t).toLowerCase())}` : on ? 'along the stretch — click to remove' : ui.costHtml(ocost, stocks)}</small></button>`;
  }).join('') + `</div></div><p class="muted">Upgrades and design cover the whole stretch up to the next junction. To change every road of the kingdom at once, use the castle.</p><button class="pbtn" data-act="roads:castle">Go to the castle</button>`;
  return html;
}

/** The optional designs of a building: small changes to its look and use, each with what it does, what it costs, and a click to build or remove it. */
/** Why a design option cannot be added yet (see `World.option_blocker`), in a few words for its button and its toast. */
function optionBlockText(code: number, name: string): string {
  const gun = /gun/i.test(name);
  return code === -11 ? 'needs a Barracks' : code === -12 ? (gun ? 'needs a Barracks that builds catapults' : 'needs a Barracks that trains knights')
    : code === -33 ? 'one weapon here: remove the other first' : code === -34 ? 'needs the Rampart first' : 'not now';
}
function optionsHtml(idx: number, kind: number, tier: number, stocks: number[], title: string): string {
  const opts = defs[kind].opts ?? [];
  if (!opts.length) return '';
  const w = lv.world, have = w.options_flat()[idx] ?? 0;
  /** Each option has its own price. */
  const priced = (bit: number) => { const oc = World.option_cost_for_flat(kind, bit), c: [number, number][] = []; for (let i = 0; i < oc.length; i += 2) c.push([oc[i], oc[i + 1]]); return c; };
  return `<div><h3>${title}</h3><div class="optlist">` + opts.map((op, i) => {
    const on = (have & (1 << i)) !== 0, locked = tier < op.t, ocost = priced(i), afford = ocost.every(([r, n]) => stocks[r] >= n);
    const why = on || locked ? 0 : w.option_blocker(idx, i);   // (a battery wants a good enough barracks, the rampart under it, and no other weapon there)
    return `<button class="pbtn opt ${on ? 'on' : ''}" data-act="opt:${i}" ${locked || why !== 0 || (!on && !afford) ? 'disabled' : ''} title="${op.d}"><span>${icon(on ? 'check' : 'cross', 13, { mono: true })} <b>${op.n}</b></span><small>${locked ? `needs ${tierName(kind, op.t)}` : why !== 0 ? optionBlockText(why, op.n) : on ? 'built — click to remove' : ui.costHtml(ocost, stocks)}</small>${kind === 47 || kind === 49 ? `<small class="muted">${op.d}</small>` : ''}</button>`;
  }).join('') + `</div></div>`;
}

// ---------- the embassy ----------
type EmbassyTab = 'building' | 'dip';
let embassyTab: EmbassyTab = 'building';
const flagImages = new Map<number, string>();
/** A small picture of a flag, for the pane (made once per design). */
function flagImage(f: Flag): string {
  const key = packFlag(f); let url = flagImages.get(key);
  if (!url) { const c = document.createElement('canvas'); c.width = 66; c.height = 42; drawFlag(c.getContext('2d')!, c.width, c.height, f); url = c.toDataURL(); flagImages.set(key, url); }
  return url;
}
/** Select the first embassy, on its Diplomacy tab; with none yet, point the way to building one. */
function openEmbassy(tab: EmbassyTab = 'dip') {
  const f = lv.world.buildings_flat();
  for (let i = 0; i * 10 < f.length; i++) if (f[i * 10] === 49) { embassyTab = tab; selectBuilding(i); return; }
  ui.toast('Build an Embassy first: it sends the caravans, envoys, treaties and armies to other villages.', 'info'); ui.setTab('build'); ui.showBuildKind(49);
}
/** The embassy's pane: a Building tab (the flags flown on its forecourt, how fast each kind of party travels, and its four upgrades) and a Diplomacy tab (the trade, treaty and attack form). */
function embassyHtml(idx: number, tier: number, stocks: number[]): string {
  const w = lv.world, tabs = (['building', 'dip'] as const).map(t => `<button class="pbtn ${embassyTab === t ? 'on' : ''}" data-act="etab:${t}" aria-pressed="${embassyTab === t}">${t === 'dip' ? 'Diplomacy' : 'Building'}</button>`).join('');
  let html = `<div class="btnrow" role="tablist">${tabs}</div>`;
  if (embassyTab === 'dip') return html + `<div id="embassy-slot"></div>`;
  const flags = foreignFlags();
  html += `<div><h3>Halls of the other cities</h3>` + (flags.length
    ? `<div class="flagrow" style="display:flex;flex-wrap:wrap;gap:6px">${flags.map(x => `<figure style="margin:0;text-align:center"><img src="${flagImage(x.flag)}" width="44" height="28" alt="${esc(x.name)}'s flag"><figcaption class="tiny muted">${esc(x.name)}</figcaption></figure>`).join('')}</div><p class="muted">Each city has its own little hall in the courtyard, with its flag on the roof${flags.length > 8 ? ' (the eight nearest cities)' : ''}.</p>`
    : `<p class="muted">No other city yet: a hall with its flag is raised here for every city that settles near you.</p>`) + `</div>`;
  const lim = w.party_limits();
  html += `<div><h3>Parties at once</h3><div class="stats"><div class="stat"><b>${lim[0]} / ${lim[1]}</b><span>${icon('envoy', 14)} Envoys, riders, heralds</span></div><div class="stat"><b>${lim[2]} / ${lim[3]}</b><span>${icon('caravan', 14)} Caravans</span></div></div><p class="muted">A higher tier lets the embassy send more out at once.</p></div>`;
  const rows: [string, number, string][] = [['caravan', 6, 'Caravans'], ['envoy', 3, 'Envoys'], ['pact', 0, 'Treaty riders'], ['marriage', 4, 'Wedding parties'], ['war', 5, 'War heralds']];
  html += `<div><h3>Speed of your parties</h3><div class="stats five">${rows.map(([ic, k, name]) => `<div class="stat"><b>${w.journey_speed_percent(k)}%</b><span>${icon(ic, 14)} ${name}</span></div>`).join('')}</div><p class="muted">The stables' horses and these upgrades both count. Parties already on the road keep their pace.</p></div>`;
  if (tier < defs[49].maxTier) {
    const uc = upgrade_cost_flat(49, tier + 1), cost: [number, number][] = []; for (let i = 0; i < uc.length; i += 2) cost.push([uc[i], uc[i + 1]]);
    const ok = cost.every(([r, n]) => stocks[r] >= n);
    html += `<div><h3>Upgrade to ${tierName(49, tier + 1)}</h3><div class="cost">${ui.costHtml(cost, stocks)}</div><p class="muted">Sends ${4 * (tier + 2)} parties and ${2 * (tier + 2)} caravans out at once, and grows the compound.</p></div><button class="pbtn primary" data-act="upgrade" ${ok ? '' : 'disabled'}>${ok ? 'Upgrade' : 'Not enough resources'}</button>`;
  } else html += `<p><b>Fully upgraded.</b></p>`;
  html += optionsHtml(idx, 49, tier, stocks, 'Upgrades');
  return html;
}

/** Give a building a number of workers (-1 auto, 0 paused). Returns true when the core took it. */
function setWorkers(idx: number, n: number, quiet = false): boolean {
  if (lv.world.set_workers(idx, n) !== 0) return false;
  commit({ op: 'workers', idx, kind: n });
  if (!quiet) { sound.click(); afterLocalChange(); updateHud(); }
  return true;
}
/** Bulk changes from the work overview: 'auto' every building, 'auto:K' or 'pause:K' every building of kind K. */
function workAll(action: string) {
  const [what, k] = action.split(':'), kind = k === undefined ? -1 : Number(k);
  const sf = lv.world.staffing_flat(); let n = 0;
  for (let i = 0; i * 5 + 4 < sf.length; i++) {
    const max = sf[i * 5 + 1], bk = sf[i * 5]; if (max <= 0 || (kind >= 0 && bk !== kind)) continue;
    const to = what === 'pause' ? 0 : -1; if (sf[i * 5 + 2] !== to && setWorkers(i, to, true)) n++;
  }
  if (n) { sound.click(); afterLocalChange(); updateHud(); }
}
/** The workers control of the selected building: assigned / wanted / max, a slider with + and − and Auto, and a note when the village is short of hands. */
function workersHtml(idx: number): string {
  const w = lv.world, sf = w.staffing_flat(), o = idx * 5, kind = sf[o], max = sf[o + 1], want = sf[o + 2], staff = sf[o + 3], scaled = sf[o + 4] === 1;
  if (!(max > 0)) return '';
  const t = parseTotals(w.staffing_totals()), shown = want < 0 ? max : Math.min(want, max);
  const note = want === 0 ? 'Paused: nobody works here, so it makes nothing. Villagers go to other buildings.'
    : scaled ? `The village has only ${t.workers} workers for the ${t.promised} you asked for by hand, so every building you set got fewer.`
    : want < 0 && staff < max ? `Short of hands: the village has ${t.workers} workers for ${t.jobs} jobs.` : want < 0 ? 'Automatic: the village shares its workers out, food and wood first.' : 'Set by you; the rest of the workers are shared out by the village.';
  return `<div><h3>Workers</h3><div class="stats"><div class="stat"><b>${icon('worker', 20)} ${staff} / ${shown}${want >= 0 ? ` <small>of ${max}</small>` : ''}</b><span>${want < 0 ? 'Auto' : want === 0 ? 'Paused' : 'Set by hand'}</span></div></div>
    <div class="btnrow wkrow"><button class="pbtn" data-act="wk:-1" ${shown <= 0 ? 'disabled' : ''} aria-label="One worker fewer">−</button>
      <span class="wkslide"><input type="range" min="0" max="${max}" value="${shown}" data-wk="1" aria-label="Workers"><b class="wkval">${shown}</b></span>
      <button class="pbtn" data-act="wk:+1" ${shown >= max ? 'disabled' : ''} aria-label="One worker more">+</button></div>
    <div class="btnrow wrap"><button class="pbtn ${want < 0 ? 'on' : ''}" data-act="wk:auto" title="Let the village decide again">Auto</button><button class="pbtn" data-act="wk:set:0">Pause</button><button class="pbtn" data-act="wk:kind" title="Give every ${esc(defs[kind].name)} this setting">Same for all ${esc(defs[kind].name)}</button></div>
    <p class="muted ${scaled || (want < 0 && staff < max) ? 'neg' : ''}">${note} <button class="pbtn" data-act="wk:overview">Work overview</button></p></div>`;
}

function onAct(a: string) {
  if (a === 'realm-help') { ui.openRealmHelp(); return; }
  if (!requireRealm(realmActionChapter(a))) return;
  keepSelection(lv.world);
  if (a.startsWith('feudal-muster:')) {
    void musterFeudalService(Number(a.split(':')[1]));
    return;
  }
  if (a.startsWith('arbitrate:')) {
    const [, first, second] = a.split(':').map(Number);
    const one = [...rivals.values()].find(r => tagOf(r.key) === first);
    const two = [...rivals.values()].find(r => tagOf(r.key) === second);
    if (one && two) {
      sendFeudal(one, 11, second);
      sendFeudal(two, 11, first);
      updateSelection();
    }
    return;
  }
  if (a.startsWith('homage:') || a.startsWith('bishop:') || a.startsWith('fief:')) {
    const [op, k, target, arg] = a.split(':'), kind = Number(k), idx = Number(target);
    if (op === 'homage') {
      const r = [...rivals.values()].find(x => tagOf(x.key) === idx);
      if (!r || !sendFeudal(r, kind, Number(arg))) ui.toast('The herald cannot be sent with those terms now.', 'info');
      else ui.toast(`Your herald sets out for ${r.name}.`, 'good');
    } else if (op === 'bishop' && lv.world.bishop_act(kind)) commit({ op: 'bishop', kind });
    else if (op === 'fief' && lv.world.fief_act(kind, idx)) commit({ op: 'fief', kind, idx });
    else ui.toast('You cannot do that now. Check the costs and requirements.', 'info');
    afterLocalChange(); updateSelection(); return;
  }
  if (a.startsWith('supply:')) {
    const [, resource, kindText] = a.split(':');
    if (resource === 'reserves') { ui.openReserves(); return; }
    if (resource === 'storage') { ui.openFlow(Number(kindText)); return; }
    const kind = Number(kindText), res = Number(resource);
    const f = lv.world.buildings_flat(), suppliers: number[] = [];
    for (let i = 0; i < f.length; i += 10) if (f[i] === kind) suppliers.push(i / 10);
    if (res >= 0 && suppliers.length) {
      if (!stockGo([res], 1, kind)) { const idx = suppliers[0]; rig.focus(f[idx * 10 + 2], f[idx * 10 + 3]); selectBuilding(idx); }
    } else { selectKind(kind); ui.showBuildKind(kind); }
    return;
  }
  if (a === 'wk:refresh') { updateHud(); return; }
  if (a === 'wk:overview') { ui.openWork(); return; }
  if (a === 'people:work' && selectedIdx !== null) { ui.openVillagers(selectedIdx); return; }
  if (a.startsWith('place:')) { placeAct(a); return; }
  if (a.startsWith('crown:')) {   // the Crown's card (crown.rs)
    const [, what, r, n] = a.split(':'), res = Number(r), amount = Number(n);
    if (what === 'attack') { void marchOnCrown(multiDets.length ? multiDets : selectedDet !== null ? [selectedDet] : []); return; }
    if (what === 'turnback') {
      const code = lv.world.crown_turn_back();
      if (code === 0) { commit({ op: 'crown', kind: 5 }); afterLocalChange(); }
      else ui.toast(code === -6 ? 'The stores cannot pay what the Crown asks.' : 'No punitive army is on the road.', 'bad');
      updateHud(); updateSelection(); return;
    }
    if (what === 'licence') {
      const code = lv.world.buy_licence();
      if (code === 0) { commit({ op: 'crown', kind: 2 }); afterLocalChange(); ui.toast('You hold the licence to crenellate.', 'good'); }
      else ui.toast(code === -6 ? 'Not enough gold for the licence.' : code === -22 ? 'The Crown will not deal with you while it thinks this ill of you.' : 'You hold it already.', 'bad');
    } else if (what === 'tribute') {
      const c = Array.from(lv.world.crown_flat()), road = Array.from(lv.world.crown_orders_flat()); let sent = 0;
      CROWN_TRIBUTE_GOODS.forEach((g, i) => { let on = 0; for (let k = 0; k + 4 < road.length; k += 5) if (road[k] === g) on += road[k + 1]; const n = Math.min(500, c[1 + i] - on); if (n > 0 && crownCart(g, n, GOLD)) sent++; });
      if (sent) ui.toast('Carts with the tribute set out for the Crown.', 'good');
      else ui.toast('The tribute owed is already on the road, or the stores cannot pay it yet.', 'info');
    } else if (what === 'sell' && crownCart(res, amount, GOLD)) ui.toast(`A cart of ${amount} ${RES[res]?.name.toLowerCase()} sets out for the Crown.`, 'info');
    else if (what === 'buy' && crownCart(GOLD, amount, res)) ui.toast(`A cart of ${amount} gold sets out to buy ${RES[res]?.name.toLowerCase()} from the Crown.`, 'info');
    else if (what === 'lic' && crownCart(res, amount, WANT_LICENCE)) ui.toast(`A cart of ${amount} ${RES[res]?.name.toLowerCase()} sets out to trade for the licence.`, 'info');
    updateHud(); updateSelection(); return;
  }
  if (a.startsWith('realm:')) {   // a decree or a charter (see realm.rs)
    const [, act, val] = a.split(':').map(Number), code = lv.world.realm_act(act, val);
    if (code === 0) { commit({ op: 'realm', kind: act, idx: val }); afterLocalChange(); updateHud(); if (act === 5) ui.toast(`${CHARTERS[val].name} granted: ${CHARTERS[val].effect}.`, 'good'); }
    else ui.toast(code === -2 ? 'Rise to a higher title to grant another charter.' : code === -3 ? 'Build a Courthouse: the manor court frees villeins.' : code === -4 ? (act === 8 ? 'Boon-work is called in summer and autumn, and not while one is on.' : 'The manor court frees villeins once a week.') : code === -5 ? 'There are no villeins left to free.' : 'That cannot be decreed.', 'bad');
    updateSelection(); return;
  }
  if (a.startsWith('manor:')) {   // runaway villeins (manor.ts): send a bailiff for ours, or answer another lord's
    const [, what, tagS, nS] = a.split(':'), tag = Number(tagS), n = Number(nS), r = [...rivals.values()].find(x => tagOf(x.key) === tag);
    if (what === 'reclaim') {
      if (!r) { ui.toast('That town is not in this world any more.', 'bad'); return; }
      const dist = roadTo(r), code = lv.world.journey_start(JK.RECLAIM, tag, n, dist);
      if (code === 0) { commit({ op: 'journey', kind: JK.RECLAIM, idx: tag, x: n, y: dist }); sound.click(); ui.toast(`Your bailiff rides to ${r.name} to demand ${n} runaway villein${n === 1 ? '' : 's'} back.`, 'info'); }
      else ui.toast(code === -8 ? 'The embassy has all its parties out: wait for one to arrive, or upgrade the embassy.' : code === -7 ? 'A bailiff is already on his way there.' : 'You cannot send a bailiff now.', 'bad');
    } else {
      const i = pendingReclaims.findIndex(p => p.tag === tag); if (i < 0) return;
      const p = pendingReclaims.splice(i, 1)[0], held = lv.world.manor_harboured(tag) - lv.world.manor_gave_back(tag), k = Math.min(n, held);
      if (what === 'give') {
        if (k > 0 && lv.world.manor_give_back(tag, k) === 0) commit({ op: 'manor', kind: 3, idx: tag, x: k, to: p.from });
        else ui.toast(`None of ${p.name}'s runaways live here any more.`, 'info');
      } else if (lv.world.manor_keep(tag, n) === 0) commit({ op: 'manor', kind: 5, idx: tag, x: n, to: p.from });
    }
    afterLocalChange(); updateHud(); updateSelection(); return;
  }
  if (selectedPlace !== null && a === 'deselect') { selectPlace(null); return; }
  if (selectedRuin !== null) {
    if (a === 'deselect') { selectRuin(null); return; }
    if (a === 'rebuild') {
      const code = lv.world.rebuild(selectedRuin);
      if (code === 0) { commit({ op: 'rebuild', idx: selectedRuin }); const ru = selectedRuin; void ru; selectedRuin = null; sound.place(2); ui.toast('The building is rising again.', 'good'); afterLocalChange(); rig.shake(0.1); }
      else ui.toast(code === -3 ? 'Something has been built there since.' : code === -104 ? `${PLACE_ERRORS[-104]}: the ruins are raised again once the fighting is over.` : 'Not enough resources.', 'bad');
    }
    return;
  }
  if (a === 'multi:upgrade') { multiUpgrade(); return; }
  if (a === 'multi:rampart') { multiRampart(); return; }
  if (a === 'multi:raise') { wallTools.raise(multiSel); return; }
  if (a === 'wallbrush') { wallTools.open(); return; }
  if (a === 'raisewall') { const at = selectedIdx; if (at !== null) wallTools.raise(wallTools.wallOf(at)); return; }   // (the selection stays as it is)
  if (a.startsWith('research:')) { doResearch(Number(a.slice(9))); return; }
  if (a === 'roads:castle') { selectBuilding(0); return; }
  if (a.startsWith('roads:up:')) {
    const target = Number(a.slice(9)), code = lv.world.upgrade_all_roads(target);
    if (code === 0) { commit({ op: 'upgrade', idx: target, kind: 2 }); sound.upgrade(); ui.toast(`Every road is now ${tierName(37, target).toLowerCase()} or better.`, 'good'); afterLocalChange(); }
    else ui.toast(code === -6 ? 'Not enough resources.' : 'Nothing to resurface.', 'bad');
    return;
  }
  if (a.startsWith('roads:opt:')) {
    const bit = Number(a.slice(10)), s0 = Array.from(lv.world.road_summary_flat()), on = s0[4 + bit] < s0[9], code = lv.world.set_all_road_options(bit, on);
    if (code === 0) { commit({ op: 'option', idx: 0, kind: bit, x: on ? 1 : 0, y: 2 }); sound.upgrade(); afterLocalChange(); }
    else ui.toast(code === -6 ? 'Not enough resources.' : code === -10 ? 'No road is good enough for that yet: resurface them first.' : 'Cannot do that.', 'bad');
    return;
  }
  if (a === 'embassy:open') { openEmbassy(); return; }   // from the Army tab, where no building is selected
  if (a === 'library:open') { openLibrary(); return; }
  if (selectedIdx === null) return;
  if (a === 'selwalls') { selectWallRun(selectedIdx); return; }
  if (a.startsWith('wk:')) {
    const sf = lv.world.staffing_flat(), o = selectedIdx * 5, row = { max: sf[o + 1], want: sf[o + 2], staff: sf[o + 3] };
    let n = row.want;
    if (a === 'wk:auto') n = -1; else if (a === 'wk:-1') n = stepWant(row, -1); else if (a === 'wk:+1') n = stepWant(row, 1);
    else if (a.startsWith('wk:set:')) n = Math.max(0, Math.min(row.max, Number(a.slice(7)) | 0));
    else if (a === 'wk:kind') { let c = 0; for (let i = 0; i * 5 + 4 < sf.length; i++) if (sf[i * 5] === sf[o] && sf[i * 5 + 1] > 0 && i !== selectedIdx) { if (setWorkers(i, row.want < 0 ? -1 : Math.min(row.want, sf[i * 5 + 1]), true)) c++; } sound.click(); afterLocalChange(); updateHud(); ui.toast(`${c + 1} ${defs[sf[o]].name.toLowerCase()} buildings set alike.`, 'info'); return; }
    if (n !== row.want) setWorkers(selectedIdx, n);
    return;
  }
  if (a === 'diplomacy') { ui.setTab('army'); document.getElementById('attack-box')?.scrollIntoView({ block: 'start' }); return; }
  if (a === 'gar+' || a === 'gar-' || a === 'garfill' || a === 'garempty') {
    const cap = lv.world.garrison_cap(selectedIdx), cur = lv.world.garrison_flat()[selectedIdx] ?? 0, avail = lv.world.army()[1];
    const wall = lv.world.buildings_flat()[selectedIdx * STRIDE] === WALL_KIND, stocks = lv.world.stocks();
    const arms = wall ? Math.min(...crossbowCost(1).map(([r, n]) => Math.floor(stocks[r] / n))) : Infinity;   // (on a wall each newcomer needs a crossbow)
    const want = a === 'gar+' ? cur + 1 : a === 'gar-' ? Math.max(0, cur - 1) : a === 'garempty' ? 0 : Math.min(cap, cur + avail, cur + arms);
    const code = lv.world.garrison_set(selectedIdx, want);
    if (code === 0) { commit({ op: 'garrison', idx: selectedIdx, kind: want }); sound.click(); afterLocalChange(); updateHud(); }
    else ui.toast(garrisonError(code, lv.world.buildings_flat()[selectedIdx * STRIDE] === WALL_KIND), 'bad');
    return;
  }
  if (a === 'repair') {
    const code = lv.world.repair(selectedIdx);
    if (code === 0) { commit({ op: 'repair', idx: selectedIdx }); sound.upgrade(); ui.toast('Repaired.', 'good'); afterLocalChange(); } else ui.toast(PLACE_ERRORS[code] ?? 'Cannot repair that.', 'bad');
    return;
  }
  if (a.startsWith('buy:')) {
    const [, rs, ns] = a.split(':'), res = Number(rs), n = Number(ns), code = lv.world.buy(res, n);
    if (code === 0) { commit({ op: 'buy', kind: res, idx: n }); sound.click(); ui.toast(`Bought ${n} ${RES[res].name.toLowerCase()}.`, 'good'); afterLocalChange(); updateHud(); }
    else ui.toast(code === -2 ? 'The stalls have not that much left.' : code === -6 ? 'You cannot pay for that.' : code === -7 ? 'The stores have no room for that.' : 'That is not for sale.', 'bad');
    return;
  }
  if (a === 'rally:0' || a === 'rally:1') { rallyPick = Number(a.slice(6)); ui.hint('Click the ground where new armies should gather.'); return; }
  if (a === 'rally:reset0' || a === 'rally:reset1') {
    const which = Number(a.slice(11));
    if (lv.world.set_rally(which, 0, 0, true) === 0) { commit({ op: 'rally', kind: 2 + which }); sound.click(); ui.toast('New armies gather at the default spot again.', 'good'); updateSelection(); }
    return;
  }
  if (a === 'zone' || a === 'zone:reset') {
    if (a === 'zone') { zoneIdx = selectedIdx; ui.hint('Click the ground where the forester should plant (within 60 of it).'); return; }
    if (lv.world.set_plant_zone(selectedIdx, -2147483648, 0) === 0) { commit({ op: 'zone', idx: selectedIdx, x: 0, y: 0 }); sound.click(); }
    return;
  }
  if (a.startsWith('field:')) {
    const mode = Number(a.slice(6));
    if (lv.world.set_field_mode(selectedIdx, mode) === 0) { commit({ op: 'field', idx: selectedIdx, kind: mode }); sound.click(); afterLocalChange(); }
    return;
  }
  if (a === 'gate') {
    const closed = lv.world.buildings_flat()[selectedIdx * 10 + 6] === 5, code = lv.world.gate_set(selectedIdx, !closed);
    if (code === 0) { commit({ op: 'gate', idx: selectedIdx, kind: closed ? 0 : 1 }); sound.click(); ui.toast(closed ? 'The gate is opened.' : 'The gate is shut and barred.', 'info'); afterLocalChange(); }
    else if (code === -2) ui.toast('Only a stone gatehouse has doors: upgrade the gate.', 'bad');
    return;
  }
  if (a === 'bridge') {
    const up = drawnUp(lv.world.buildings_flat()[selectedIdx * 10 + 6], lv.world.battle_active());
    const code = lv.world.drawbridge_set(selectedIdx, !up);
    if (code === 0) { commit({ op: 'bridge', idx: selectedIdx, kind: up ? 0 : 1 }); sound.click(); ui.toast(up ? 'The drawbridge is lowered.' : 'The drawbridge is drawn up.', 'info'); afterLocalChange(); }
    else if (code === -3) ui.toast('Soldiers are still crossing the drawbridge.', 'bad');
    return;
  }
  if (a === 'embassy:open') { openEmbassy(); return; }
  if (a.startsWith('etab:')) { embassyTab = a.slice(5) === 'dip' ? 'dip' : 'building'; updateSelection(); return; }
  if (a.startsWith('opt:')) {
    const bit = Number(a.slice(4)), on = ((lv.world.options_flat()[selectedIdx] ?? 0) & (1 << bit)) === 0, isRoad = lv.world.buildings_flat()[selectedIdx * 10] === 37;
    const code = isRoad ? lv.world.set_road_option(selectedIdx, bit, on) : lv.world.set_option(selectedIdx, bit, on);
    if (code === 0) { commit(isRoad ? { op: 'option', idx: selectedIdx, kind: bit, x: on ? 1 : 0, y: 1 } : { op: 'option', idx: selectedIdx, kind: bit, x: on ? 1 : 0 }); sound.upgrade(); afterLocalChange(); } else { const name = defs[lv.world.buildings_flat()[selectedIdx * 10]].opts?.[bit]?.n ?? 'That'; ui.toast([-11, -12, -33, -34].includes(code) ? `${name}: ${optionBlockText(code, name)}.` : code === -6 ? 'Not enough resources.' : code === -10 ? 'This building needs a better tier first.' : 'Cannot do that.', 'bad'); }
    return;
  }
  if (a === 'hero') { const code = lv.world.hero_hire(); if (code === 0) { commit({ op: 'hero' }); sound.upgrade(); afterLocalChange(); } else ui.toast(code === -6 ? 'Not enough coin (150).' : code === -4 ? 'You already have a lord.' : 'Cannot do that.', 'bad'); return; }
  if (a === 'deselect') { selectBuilding(null); return; }
  const w = lv.world;
  if (a === 'upgrade') {
    const road = w.buildings_flat()[selectedIdx * 10] === 37, code = road ? w.upgrade_road(selectedIdx) : w.upgrade(selectedIdx);
    if (code === 0) { const f = w.buildings_flat(), o = selectedIdx * 10; commit(road ? { op: 'upgrade', idx: selectedIdx, kind: 1 } : { op: 'upgrade', idx: selectedIdx }); ui.toast('Building upgraded.', 'good'); sound.upgrade(); placedFx(f[o], f[o + 2], f[o + 3], true); }
    else { ui.toast(upgradeRefusal(code, PLACE_ERRORS), 'bad'); sound.error(); }   // (every refusal says why: -6 and -10 used to be silent, audit A1.10)
    afterLocalChange(selectedIdx ?? undefined);
  } else if (a === 'demolish') {
    // ask first (touch audit T3): one tap on Demolish, in the Selected panel or the long-press menu, pulled the building down at once, and on a moving bottom sheet that is an easy mis-tap
    const idx = selectedIdx, kind = w.buildings_flat()[idx * 10], tier = w.buildings_flat()[idx * 10 + 1];
    void ui.confirm(`${demolitionTip(w, idx)} This cannot be undone.`, 'Demolish', `Demolish the ${tierName(kind, tier)}?`).then(yes => {
      if (!yes || lv.world !== w || selectedIdx !== idx || w.buildings_flat()[idx * 10] !== kind) return;   // (the village or the selection changed while the question was open)
      if (w.demolish(idx)) { commit({ op: 'demolish', idx }); sound.demolish(); selectedIdx = null; afterLocalChange(); rig.shake(0.25); }
      else if (w.battle_active()) { ui.toast(`${PLACE_ERRORS[-104]}: nothing is pulled down while the fighting goes on.`, 'bad'); sound.error(); }
    });
  }
}

// ---------- input ----------
const ray = new THREE.Raycaster(), ndc = new THREE.Vector2(), tmpSize = new THREE.Vector2();
/** The in-game right-click menu: what it offers depends on what is under the pointer. */
function openContext(e: PointerEvent) {
  const r = pointerRay(e), hit = terrain.pick(r.ray), items: Parameters<UI['ctxMenu']>[3] = [];
  const det = pickArmy(e, r, hit), idx = det === null ? pickBuilding(r) : null, ruin = det === null && idx === null ? lv.ruins.pick(r) : null;
  let title = 'The land';
  if (det !== null) {
    selectDet(det); title = `Army ${det}`;
    items.push({ label: 'Halt', sub: 'G', run: () => detAction('halt', det) }, { label: 'Send home', sub: 'B', run: () => detAction('recall', det) }, '-', { label: 'Split in two', run: () => detAction('split', det) }, ...(paceParts(detUnits(det) ?? []).length > 1 ? [{ label: 'Split by pace', sub: 'T', run: () => detAction('pace', det) }] : []), { label: 'Merge with nearest', sub: 'J', run: () => detAction('merge', det) }, '-', { label: 'Enter the place here', run: () => visitPlace(det) });
  } else if (idx !== null) {
    selectBuilding(idx);
    const f = lv.world.buildings_flat(), o = idx * 10, kind = f[o], tier = f[o + 1], hp = lv.world.building_health(), hurt = hp[idx * 3 + 1] > 0 && hp[idx * 3] / hp[idx * 3 + 1] < 0.995 && hp[idx * 3 + 2] <= 0;
    title = tierName(kind, tier);
    if (tier < defs[kind].maxTier) items.push({ label: 'Upgrade', run: () => { selectBuilding(idx); onAct('upgrade'); } });
    if (hurt) items.push({ label: 'Repair', run: () => { selectBuilding(idx); onAct('repair'); } });
    if (kind === 22 && tier >= 2) items.push({ label: f[o + 6] === 5 ? 'Open the gate' : 'Close the gate', run: () => { selectBuilding(idx); onAct('gate'); } });
    if (kind === 23) items.push({ label: drawnUp(f[o + 6], lv.world.battle_active()) ? 'Lower the drawbridge' : 'Raise the drawbridge', run: () => { selectBuilding(idx); onAct('bridge'); } });
    if (kind === 2 && tier >= 2) items.push({ label: 'Fill with crossbowmen', run: () => { selectBuilding(idx); onAct('garfill'); } });
    if (kind === 3 || kind === 26) items.push({ label: 'Fill with archers', run: () => { selectBuilding(idx); onAct('garfill'); } }, { label: 'Empty the tower', run: () => { selectBuilding(idx); onAct('garempty'); } });
    if (kind === 15 || kind === 49) items.push({ label: 'Diplomacy…', run: () => onAct('diplomacy') });
    if (kind !== 15) items.push('-', { label: 'Demolish', tip: demolitionTip(lv.world, idx), run: () => { selectBuilding(idx); onAct('demolish'); } });
    if (items.length === 0) items.push({ label: 'Nothing to do here', disabled: true });
  } else if (ruin !== null) {
    selectRuin(ruin); const ru = lv.world.ruins_flat(); title = 'Ruins'; void ru;
    items.push({ label: 'Rebuild', run: () => { selectRuin(ruin); onAct('rebuild'); } });
  } else {
    let rival: Rival | null = null; for (const rv of rivals.values()) if (rv.village.pick(r) !== null) { rival = rv; break; }
    if (rival) { const rv = rival; title = `${rv.name}'s village`; items.push({ label: 'March on this village…', run: () => openEmbassy() }, '-'); }
    if (hit) {
      items.push({ label: 'Look here', run: () => rig.focus(hit.x, hit.z) }, { label: 'Build here…', run: () => ui.setTab('build') });
      for (const id of lv.field.ids()) items.push({ label: `March Army ${id} here`, run: () => { selectDet(id); void orderArmies([id], () => orderMarch(id, hit.x, hit.z)); } });
    }
    const soldiers = Array.from(lv.world.army()).slice(0, 6);
    if (soldiers.some(n => n > 0)) items.push('-', { label: 'Muster every soldier', sub: 'F', run: () => doMuster(soldiers, true) });
  }
  // the world may change while the menu is open (a fire, a raid): then the building indices have moved, so do nothing rather than act on the wrong one
  const cnt = lv.world.building_count();
  for (const it of items) if (it !== '-' && it.run) { const run = it.run; it.run = () => { if (lv.world.building_count() !== cnt) { ui.toast('Things changed while the menu was open — try again.', 'info'); return; } run(); }; }
  ui.ctxMenu(e.clientX, e.clientY, title, items, fingerLike(e));
}

/** The building under the pointer. A hand-drawn road piece has no model to hit, so it is found by the ground under the pointer: that way it can be selected and taken away again. */
/** The road piece nearest to a spot on the ground if the spot is on or beside a road (within the road's width and a bit more): the roads are long thin strips, so a click anywhere on one picks the
 *  piece of that stretch nearest to the click, not only a click right on a piece (they stand up to nine units apart). */
let roadLinesCache: { w: World; key: string; lines: ReturnType<typeof parseRoadLines> } | null = null;
function roadAt(x: number, z: number): number | null {
  const w = lv.world, f = w.buildings_flat(), key = `${w.building_count()}:${w.terrain_version()}`;
  if (roadLinesCache?.w !== w || roadLinesCache.key !== key) roadLinesCache = { w, key, lines: joinLines(parseRoadLines(w.road_lines_flat())) };
  const lines = roadLinesCache.lines;
  let near = false;
  for (const l of lines) {
    if (l.kind !== 1) continue;
    for (let k = 2; k + 1 < l.pts.length && !near; k += 2) {
      const ax = l.pts[k - 2], az = l.pts[k - 1], dx = l.pts[k] - ax, dz = l.pts[k + 1] - az, t = Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz || 1)));
      if (Math.hypot(x - (ax + dx * t), z - (az + dz * t)) <= 2.6) near = true;
    }
    if (near) break;
  }
  let best = -1, bd = near ? 12 : 3.2;
  for (let k = 0; k < f.length; k += 10) if (f[k] === 37) { const d = Math.hypot(f[k + 2] - x, f[k + 3] - z); if (d < bd) { bd = d; best = k / 10; } }
  return best >= 0 ? best : null;
}
function pickBuilding(r: THREE.Raycaster): number | null {
  const i = lv.pick(r); if (i !== null) return i;
  const hit = terrain.pick(r.ray); if (!hit) return null;
  return roadAt(hit.x, hit.z);
}
function pointerRay(e: { clientX: number; clientY: number }) {
  const rect = cachedRect(ui.canvas);
  ndc.set(2 * (e.clientX - rect.left) / rect.width - 1, 1 - 2 * (e.clientY - rect.top) / rect.height);
  ray.setFromCamera(ndc, rig.cam);
  return ray;
}

/** Mines, quarries and clay pits stand against the deposit they work: the building snaps to the nearest matching deposit under the pointer, a few units in front of it on the side
 *  the pointer is on (anywhere round it), turned so its door faces away from the deposit. Returns where to build (relative to the hall) and the turn, or null when there is no such deposit near the pointer. */
const SHORE_KINDS = new Set([29, 35, 41]);
let lastPortSnap: { world: World; key: string; spot: Float32Array } | undefined;
function buildingSnap(kind: number, dx: number, dy: number): { dx: number; dy: number; rot: number } | null {
  if (SHORE_KINDS.has(kind)) {
    const w = lv.world;
    let s: Float32Array;
    if (kind === 35) {
      const key = `${dx}:${dy}:${w.terrain_version()}:${w.building_count()}:${w.tick()}`;
      if (lastPortSnap?.world !== w || lastPortSnap.key !== key) lastPortSnap = { world: w, key, spot: w.port_snap(dx, dy) };
      s = lastPortSnap.spot;
    } else s = kind === 29 ? w.waterwheel_snap(dx, dy) : w.fishing_hut_snap(dx, dy);
    return s.length ? { dx: s[0], dy: s[1], rot: s[2] } : null;
  }
  if (kind === 23) { const s = lv.world.drawbridge_snap(dx, dy); return s.length ? { dx: s[0], dy: s[1], rot: s[2] } : null; }   // a drawbridge snaps onto the moat and lies square across it
  if (kind === 36) { const s = lv.world.toll_snap(dx, dy); return s.length ? { dx: s[0], dy: s[1], rot: s[2] } : null; }   // a toll post snaps onto the nearest road, its gate along it, so the road runs through the gate
  const d = defs[kind]; if (d.req !== 1) return null;
  const f = lv.world.deposits_flat(), px = lv.ox + dx, pz = lv.oz + dy;
  let best = -1, bd = 18 * 18;
  for (let i = 0; i + 4 < f.length; i += 5) {
    if (f[i] !== d.reqArg || f[i + 3] <= 0 || terrain.heightAt(f[i + 1], f[i + 2]) < 0.3) continue;
    const q = (f[i + 1] - px) ** 2 + (f[i + 2] - pz) ** 2; if (q < bd) { bd = q; best = i; }
  }
  if (best < 0) return null;
  const nx = f[best + 1], nz = f[best + 2];
  // it stands on the side of the deposit the pointer is on (in 24 steps all the way round), not just the side facing the village
  let ux = px - nx, uz = pz - nz; if (Math.hypot(ux, uz) < 0.8) { ux = lv.ox - nx; uz = lv.oz - nz; }
  const ang = Math.round(Math.atan2(uz, ux) / (Math.PI / 12)) * (Math.PI / 12); ux = Math.cos(ang); uz = Math.sin(ang);
  const off = kind === 6 ? 4.6 : 3.8, a = Math.atan2(ux, uz);   // (the model's door looks along +z; a turn of r steps points it at (sin, cos) of r * 45 degrees)
  return { dx: Math.round(nx + ux * off - lv.ox), dy: Math.round(nz + uz * off - lv.oz), rot: ((Math.round(a / (Math.PI / 4)) % 8) + 8) % 8 };
}

/** Where a road point clicked at (x, z) goes: onto the node or piece of road within reach, or where it was clicked. */
function roadPoint(x: number, z: number): { x: number; z: number; snapped: boolean } {
  const sn = lv.world.road_snap(Math.round(x - lv.ox), Math.round(z - lv.oz));
  return sn.length ? { x: lv.ox + sn[0], z: lv.oz + sn[1], snapped: true } : { x, z, snapped: false };
}
function roadReset() { roadPts = []; roadSnapped = [false, false]; if (typeof penPreview !== 'undefined') penPreview?.clear(); lv?.nodes.highlight(null); }
let roadSnapped: [boolean, boolean] = [false, false];   // whether the first and the last point clicked snapped onto something
/** Show the road the clicks and the pointer would make: a post at every piece (green where it can go, red where not) and the curve through them. */
function roadPreview(hover: { x: number; z: number; snapped: boolean } | null) {
  const w = lv.world, ctrl: Pt[] = [...roadPts]; if (hover) ctrl.push(hover);
  if (!ctrl.length) { penPreview.clear(); return; }
  const pieces = subdivide(ctrl), line = curve(pieces), stocks = Array.from(w.stocks());
  const snappedAt = (i: number) => (i === 0 && roadSnapped[0]) || (hover?.snapped && i === pieces.length - 1);
  let bad = 0; const posts = pieces.map((q, i) => { const ok = snappedAt(i) || w.road_can(Math.round(q.x - lv.ox), Math.round(q.z - lv.oz)) === 0; if (!ok) bad++; return { x: q.x, z: q.z, ok }; });
  penPreview.set(posts, line);
  const wood = Math.max(0, pieces.length - (roadSnapped[0] ? 1 : 0) - (hover?.snapped ? 1 : 0));
  ui.hint(ctrl.length < 2 ? placeHint(37) : `Road: ${pieces.length} points, ${wood} wood${stocks[0] < wood ? ' — not enough wood' : ''}${bad ? ` · ${bad} of the points cannot be laid (check the map edge, water and obstructions)` : ''} · double-click or Enter to build`, bad > 0 || stocks[0] < wood);
}
function roadHover(e: { clientX: number; clientY: number }) {
  if (ghost) ghost.visible = false; if (ghostRing) ghostRing.visible = false; if (levelDisc) levelDisc.visible = false; anchorGhost?.hide(); anchorKey = ''; covGhost(null);
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) { lv.nodes.highlight(null); return; }
  const p = roadPoint(hit.x, hit.z); lv.nodes.highlight(p.snapped ? p : null); roadPreview(p);
}
/** Click: add a point. A click on a node or a road ends it (when there is a start), a quick second click on the same point ends it too. */
function roadClick(hx: number, hz: number) {
  const p = roadPoint(hx, hz), now = performance.now(), last = roadPts[roadPts.length - 1];
  if (!roadPts.length) { roadPts.push({ x: p.x, z: p.z }); roadSnapped = [p.snapped, false]; roadLastClick = now; roadPreview(null); return; }
  if (last && now - roadLastClick < 350 && Math.hypot(p.x - last.x, p.z - last.z) < 4) { roadCommit(); return; }
  roadPts.push({ x: p.x, z: p.z }); roadLastClick = now;
  if (p.snapped && roadPts.length >= 2) { roadSnapped[1] = true; roadCommit(); return; }
  roadPreview(null);
}
function roadCommit() {
  const picked = [...roadPts]; roadPts = [];
  if (picked.length < 2) { roadReset(); return; }
  const pts = subdivide(picked); if (pts.length > 64) { ui.toast('That road is too long for one go: lay it in stretches.', 'bad'); roadReset(); return; }
  const flat = pts.flatMap(q => [Math.round(q.x - lv.ox), Math.round(q.z - lv.oz)]), before = lv.world.building_count();
  const code = lv.world.lay_road(Int32Array.from(flat)), made = lv.world.building_count() - before;
  if (made > 0) { commit({ op: 'road', units: flat }); afterLocalChange(); sound.place(2); updateHud(); const reaches = (lv.world.road_joined_flat()[lv.world.building_count() - 1] ?? 0) === 1;
    ui.toast(code < 0 ? `${made} points of the road laid — ${PLACE_ERRORS[code] ?? 'then something was in the way'}.` : reaches ? 'Road laid — it reaches the castle.' : 'Road laid — it does not reach the castle yet: workplaces on it still work at half pace.', code < 0 || !reaches ? 'info' : 'good'); }
  else { ui.toast(PLACE_ERRORS[code] ?? 'Nothing could be laid there.', 'bad'); sound.error(); }
  roadReset(); lv.nodes.setActive(selectedKind === 37);
}

function setLevelRadius(r: number) { levelR = r; levelCode = 99; levelHintKey = ''; ui.setLevelCost(Array.from(World.level_cost_flat(r))); drawLevelBar(); ui.hint(placeHint(LEVEL_TOOL)); updateHud(); }
/** Choose the height the level-ground tool levels to: a number (kept to half-unit steps) or Auto (the land round the patch). */
function setLevelHeight(h: number) {
  const value = h < 0 ? LEVEL_AUTO : clampLevelHeight(h), kind = selectedKind;
  if (isEarthwork(kind)) earthworkH = value;
  else if (kind === LEVEL_TOOL) levelH = value;
  else return;
  levelCode = 99; levelHintKey = ''; ghostCode = 99;
  drawLevelBar(); ui.hint(placeHint(kind)); if (lastGhostE) updateGhost(lastGhostE);
}

function placementCheck(w: World, kind: number, dx: number, dy: number) {
  return isEarthwork(kind) && earthworkH >= 0 ? w.earthwork_check(kind, dx, dy, earthworkH) : w.can_place(kind, dx, dy);
}

function buildingTarget(kind: number, dx: number, dy: number) {
  const snap = buildingSnap(kind, dx, dy);
  if (!snap && SHORE_KINDS.has(kind)) return { dx, dy, rot, code: -16 };
  const target = snap ?? { dx, dy, rot };
  return { ...target, code: placementCheck(lv.world, kind, target.dx, target.dy) };
}
/** The level-ground tool's bar at the bottom: the patch sizes and the Target height (Auto or a number, with the ground height under the pointer). */
function drawLevelBar() {
  let bar = document.getElementById('levelbar');
  const raisingOrLowering = isEarthwork(selectedKind);
  if (!raisingOrLowering && selectedKind !== LEVEL_TOOL) { bar?.remove(); return; }
  const btn = 'cursor:pointer;border-radius:5px;border:1px solid #6d5a38;background:#2a2014;color:#f1e4c3;font:12px system-ui,sans-serif';
  if (!bar) {
    bar = document.createElement('div'); bar.id = 'levelbar'; bar.className = 'tool-panel';
    bar.innerHTML = `<div id="level-sizes" style="display:flex;gap:4px"></div>
      <div id="level-height" style="display:flex;flex-direction:column;gap:3px;justify-content:center;min-width:230px;border-left:1px solid #6d5a38;padding-left:10px">
        <div style="display:flex;gap:6px;align-items:center"><b>Target height</b><span id="lh-val" style="color:#ffe08a"></span><button id="lh-auto" title="Level to the land just outside the patch" style="${btn};margin-left:auto;padding:2px 8px">Auto</button></div>
        <div style="display:flex;gap:6px;align-items:center"><input id="lh-range" aria-label="Target height" type="range" min="${LEVEL_HEIGHT.min}" max="${LEVEL_HEIGHT.max}" step="${LEVEL_HEIGHT_STEP}" style="flex:1"><input id="lh-num" aria-label="Target height in units" type="number" inputmode="decimal" enterkeyhint="done" min="${LEVEL_HEIGHT.min}" max="${LEVEL_HEIGHT.max}" step="${LEVEL_HEIGHT_STEP}" style="width:56px"></div>
        <div id="lh-ground" style="opacity:.8"></div></div>`;
    bar.onclick = e => {
      const t = e.target as HTMLElement; const b = t.closest<HTMLElement>('[data-r]'); if (b) { setLevelRadius(Number(b.dataset.r)); return; }
      if (t.id === 'lh-auto') setLevelHeight(LEVEL_AUTO);
    };
    const range = bar.querySelector<HTMLInputElement>('#lh-range')!, num = bar.querySelector<HTMLInputElement>('#lh-num')!;
    range.oninput = () => setLevelHeight(Number(range.value));
    num.onchange = () => { const v = Number(num.value); if (num.value !== '' && Number.isFinite(v)) setLevelHeight(v); else drawLevelBar(); };
    num.onkeydown = e => e.stopPropagation(); num.onkeyup = e => e.stopPropagation();   // (typing a height must not trigger the game's keys)
    document.getElementById('tool-dock')!.appendChild(bar);
  }
  bar.querySelector<HTMLElement>('#level-height')!.style.borderLeftWidth = raisingOrLowering ? '0' : '1px';
  bar.querySelector<HTMLElement>('#level-height')!.style.paddingLeft = raisingOrLowering ? '0' : '10px';
  bar.querySelector('#level-sizes')!.innerHTML = raisingOrLowering ? '' : LEVEL_SIZES.map(r => `<button data-r="${r}" title="Level a patch ${r} wide" style="cursor:pointer;min-width:44px;padding:5px 6px;border-radius:5px;border:1px solid ${r === levelR ? '#ffe08a' : '#6d5a38'};background:${r === levelR ? '#7a5a22' : '#2a2014'};color:#f1e4c3;font:16px system-ui,sans-serif"><span style="display:block;line-height:0;height:24px">${icon('levelground', 24, { mono: true })}</span><span style="font-size:12px">${r}</span></button>`).join('');
  const height = raisingOrLowering ? earthworkH : levelH, auto = height < 0;
  const autoText = raisingOrLowering ? `Auto (${selectedKind === 33 ? '+2.2' : '−2.2'})` : 'Auto (the land round it)';
  bar.querySelector('#lh-val')!.textContent = auto ? autoText : levelHeightLabel(height);
  bar.querySelector('#lh-ground')!.textContent = '';
  const range = bar.querySelector<HTMLInputElement>('#lh-range')!, num = bar.querySelector<HTMLInputElement>('#lh-num')!, ab = bar.querySelector<HTMLElement>('#lh-auto')!;
  if (document.activeElement !== num) num.value = auto ? '' : String(height);
  num.placeholder = 'Auto'; ab.title = autoText; range.value = String(auto ? 5 : height); range.style.opacity = auto ? '.55' : '1';
  ab.style.background = auto ? '#7a5a22' : '#2a2014'; ab.style.borderColor = auto ? '#ffe08a' : '#6d5a38';
}

function placementError(kind: number, code: number) {
  if (kind === 35 && code === -16) return 'Choose a shore with enough open water for the pier.';
  if (code === -2 && [23, 24, 35, 37, 38].includes(kind)) return 'Outside the buildable map';
  return PLACE_ERRORS[code] ?? 'Cannot build here';
}
/** Hover with the level-ground tool: a ring and a flat disc at the height the patch would be levelled to (ring green when it can be done, red with the reason when not; disc blue where
 *  earth is added, orange where it is cut away), and what it costs. */
function levelHover(e: { clientX: number; clientY: number }) {
  lastGhostE = e;
  if (ghost) ghost.visible = false; covGhost(null);
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) { ghostRing.visible = false; levelDisc.visible = false; anchorGhost?.hide(); anchorKey = ''; return; }
  const w = lv.world, dx = Math.round(hit.x - lv.ox), dy = Math.round(hit.z - lv.oz), code = w.level_check(dx, dy, levelR, levelH);
  const ground = w.height_at(hit.x, hit.z);
  const planned = code === 0 || code === -6 || code === -26;
  const h = planned ? w.level_target(dx, dy, levelR, levelH) : ground;
  // the mean of the ground inside the patch tells filling from cutting
  let sum = 0, n = 0; for (let k = 0; k < 13; k++) { const a = k === 0 ? 0 : (k - 1) * Math.PI / 6, r = k === 0 ? 0 : levelR * (k % 2 ? 0.45 : 0.9); sum += w.height_at(lv.ox + dx + Math.cos(a) * r, lv.oz + dy + Math.sin(a) * r); n++; }
  const work = levelWork(sum / n, h);
  const y = (h > -100 ? h : 0);
  ghostRing.visible = true; ghostRing.position.set(lv.ox + dx, y + 0.14, lv.oz + dy); ghostRing.scale.setScalar(levelR); ghostRing.rotation.y = 0;
  (ghostRing.material as THREE.MeshBasicMaterial).color.setHex(code === 0 ? 0x66ff88 : 0xff6655);
  levelDisc.visible = planned; levelDisc.position.set(lv.ox + dx, y + 0.08, lv.oz + dy); levelDisc.scale.setScalar(levelR);
  (levelDisc.material as THREE.MeshBasicMaterial).color.setHex(work.kind === 'cut' ? 0xffa940 : work.kind === 'fill' ? 0x5fb3ff : 0xd8d8d8);
  const gl = document.getElementById('lh-ground'); if (gl) gl.textContent = `Ground here: ${ground.toFixed(1)}` + (planned ? ` · patch to ${h.toFixed(1)}` : '');
  const cost = Array.from(World.level_cost_flat(levelR)); const costText = cost.length ? ' · costs ' + Array.from({ length: cost.length / 2 }, (_, i) => `${cost[2 * i + 1]} ${RES[cost[2 * i]].name.toLowerCase()}`).join(', ') : '';
  const text = code === 0 ? `Level ${levelR} wide to ${h.toFixed(1)}${levelH < 0 ? ' (Auto)' : ''}: ${work.kind === 'even' ? 'the ground is already about that height' : work.kind === 'fill' ? `earth added, about ${work.by.toFixed(1)} on average` : `earth cut away, about ${work.by.toFixed(1)} on average`}${costText} — click to level · R changes the size`
    : code === -6 ? `${PLACE_ERRORS[code]}${costText}` : PLACE_ERRORS[code] ?? 'Cannot level here';
  const key = `${code}|${text}`; if (key !== levelHintKey) { levelHintKey = key; levelCode = code; ui.hint(text, code !== 0); }
}
/** Hover with the planting brush: a ring the size of the brush. */
function plantHover(e: { clientX: number; clientY: number }) {
  lastGhostE = e;
  if (ghost) ghost.visible = false; covGhost(null);
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) { ghostRing.visible = false; return; }
  ghostRing.visible = true; ghostRing.position.set(hit.x, hit.y + 0.14, hit.z); ghostRing.scale.setScalar(plantR); ghostRing.rotation.y = 0;
  (ghostRing.material as THREE.MeshBasicMaterial).color.setHex(0x66ff88);
}
/** Click with the planting brush: the core plants what fits (trees keep their distance, stay off buildings and water and inside your land) for a wood each. */
function plantClick(e: { clientX: number; clientY: number }) {
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) return;
  const dx = Math.round(hit.x - lv.ox), dy = Math.round(hit.z - lv.oz), n = lv.world.plant_trees(dx, dy, plantR);
  if (n > 0) { commit({ op: 'plant', x: dx, y: dy, kind: plantR }); afterLocalChange(); sound.place(3); updateHud(); ui.hint(`Planted ${n} tree${n === 1 ? '' : 's'}. ${placeHint(PLANT_TOOL)}`); }
  else { const msg = lv.world.stocks()[0] < 1 ? 'No wood to plant with.' : 'No room to plant here: trees need free ground inside your land.'; ui.hint(msg, true); ui.toast(msg, 'bad'); sound.error(); }
}
/** The rally point of the barracks (0) or the castle (1): where a new army stands. By default it is outside, at the road node in front of the building. */
function rallyHtml(which: number) {
  const r = lv.world.rally_flat(which), mine = r[2] === 1, name = which === 0 ? 'barracks' : 'castle';
  return `<div><h3>Rally point</h3><p class="muted">New armies from the ${name} gather ${mine ? 'at the spot you chose' : 'outside, at the road in front of it'} (${Math.round(r[0])}, ${Math.round(r[1])}).</p><div class="btnrow" style="flex-wrap:wrap"><button class="pbtn" data-act="rally:${which}">Set rally point…</button>${mine ? `<button class="pbtn" data-act="rally:reset${which}">Back to the default</button>` : ''}</div></div>`;
}
/** A click on the ground while a rally point is being chosen. */
function rallyClick(e: { clientX: number; clientY: number }) {
  const which = rallyPick; rallyPick = null; if (which === null) return;
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) return;
  const x = Math.round(hit.x), y = Math.round(hit.z);
  if (lv.world.set_rally(which, x, y, false) === 0) { commit({ op: 'rally', kind: which, x, y }); sound.click(); ui.toast('New armies will gather there.', 'good'); updateSelection(); }
  else ui.toast('Armies cannot gather there: pick open ground within the village.', 'bad');
  ui.hint('');
}
/** A click on the ground while a forester's zone is being chosen: it plants round that spot from now on. */
function zoneClick(e: { clientX: number; clientY: number }) {
  const idx = zoneIdx; zoneIdx = null; if (idx === null) return;
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) return;
  const f = lv.world.buildings_flat(), o = idx * 10, dx = Math.round(hit.x - f[o + 2]), dy = Math.round(hit.z - f[o + 3]);
  if (lv.world.set_plant_zone(idx, dx, dy) === 0) { commit({ op: 'zone', idx, x: dx, y: dy }); sound.click(); ui.toast('The forester will plant there.', 'good'); }
  else ui.toast('Too far from the forester: the planting zone must be within 60 of it.', 'bad');
  ui.hint('');
}

/** Click with the level-ground tool. */
function levelClick(e: { clientX: number; clientY: number }) {
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) return;
  const dx = Math.round(hit.x - lv.ox), dy = Math.round(hit.z - lv.oz), code = lv.world.level_ground(dx, dy, levelR, levelH);
  if (code === 0) { commit(levelH < 0 ? { op: 'level', x: dx, y: dy, kind: levelR } : { op: 'level', x: dx, y: dy, kind: levelR, h: levelH }); levelCode = 99; levelHintKey = ''; afterLocalChange(); sound.place(3); ui.toast('The ground is levelled.', 'good'); levelHover(e); }
  else { ui.hint(PLACE_ERRORS[code] ?? 'Cannot level here', true); ui.toast(PLACE_ERRORS[code] ?? 'Cannot level here', 'bad'); sound.error(); }
}

/** The road anchors of the building being placed (see render/anchorghost.ts): its node rings (and stub from the door) from the core's own node computation, and the nodes or roads they would join. */
function showAnchors(key: string, nodes: number[], door: { x: number; z: number } | null, ok: boolean) {
  if (!anchorGhost || key === anchorKey) return;
  anchorKey = key;
  const shape = anchorShape(nodes, nodes.length === 2 ? door : null), w = lv.world;
  const joins = shape.rings.map(r => { const s = w.road_snap(Math.round(r.x - lv.ox), Math.round(r.z - lv.oz)); return s.length === 4 ? { x: lv.ox + s[0], z: lv.oz + s[1] } : null; });
  anchorGhost.show(shape, joins, ok);
}

function hidePlacementGhost() {
  blockRings.forEach(r => (r.visible = false));
  terrain.clearPreview(); previewKey = ''; previewKey2 = ''; ghostCode = 99;
  if (ghost) ghost.visible = false;
  ghostRing.visible = false; builderRangeRing.visible = false;
  if (levelDisc) levelDisc.visible = false;
  anchorGhost?.hide(); anchorKey = ''; covGhost(null); snapGhost?.clear();
}

function updateGhost(e: { clientX: number; clientY: number }) {
  lastGhostE = e;
  if (selectedKind === PLANT_TOOL) { plantHover(e); return; }
  if (selectedKind === PAINT_TOOL) { if (ghost) ghost.visible = false; paintTool.hover(e); return; }
  if (selectedKind === LEVEL_TOOL) { levelHover(e); return; }
  if (selectedKind === 37) { roadHover(e); return; }
  if (selectedKind === null || !ghost) return;
  const hit = terrain.pick(pointerRay(e).ray);
  if (!hit) { placedPointer = null; hidePlacementGhost(); return; }
  const w = lv.world, dx = Math.round(hit.x - lv.ox), dy = Math.round(hit.z - lv.oz);
  if (placedPointer?.dx === dx && placedPointer.dy === dy) return;
  placedPointer = null;
  if (selectedKind === 38) {   // a bridge snaps to the water: the ghost shows the crossing it would make, stretched to its real length
    const bp = w.bridge_preview(dx, dy), code = bp[0];
    if (bp.length < 8) { ghost.visible = false; ghostRing.visible = false; if (levelDisc) levelDisc.visible = false; anchorGhost?.hide(); anchorKey = ''; builderRangeRing.visible = false; if (code !== ghostCode) { ghostCode = code; ui.hint(placementError(38, code), true); } return; }
    const [, cx, cz, ang, len, span, planks, wood] = Array.from(bp), ux = Math.cos(ang), uz = Math.sin(ang), hA = terrain.heightAt(cx - ux * len / 2, cz - uz * len / 2), hB = terrain.heightAt(cx + ux * len / 2, cz + uz * len / 2);
    terrain.clearPreview(); previewKey = '';
    ghost.visible = true; ghostRing.visible = false; if (levelDisc) levelDisc.visible = false; showAnchors(`38:${cx.toFixed(1)}:${cz.toFixed(1)}:${code}`, Array.from(bp).slice(8, 12), null, code === 0); ghost.position.set(cx, (hA + hB) / 2, cz); ghost.rotation.set(0, -ang, 0); ghost.scale.set(len / 10, 1, 1);
    const key = `${code}:${cx.toFixed(1)}:${cz.toFixed(1)}`;
    if (key !== previewKey2) {
      previewKey2 = key; ghostCode = code;
      ghost.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh) { const mm = m.material as THREE.MeshStandardMaterial; mm.emissive.setHex(code === 0 ? 0x22cc55 : 0xdd2a1a); mm.emissiveIntensity = code === 0 ? 0.32 : 0.5; } });
      ui.hint(code === 0 ? `Bridge · ${span.toFixed(0)} units of water, ${len.toFixed(0)} long · ${planks} planks, ${wood} wood · supports go in the middle where needed · click to build` : PLACE_ERRORS[code] ?? 'Cannot build here', code !== 0);
    }
    return;
  }
  if (ghost.scale.x !== 1) ghost.scale.set(1, 1, 1);
  let { code, dx: gx, dy: gy, rot: grot } = buildingTarget(selectedKind, dx, dy);
  const shore = SHORE_KINDS.has(selectedKind);
  // a gate takes the place of a wall piece and lines up with the wall; a tower dropped near a wall run does the same (anywhere else it stands where it is put)
  const snap = selectedKind === 22 || selectedKind === 3 ? wallSnap(selectedKind, hit.x, hit.z) : null;
  if (selectedKind === 3 && !!snap?.base.length !== ghostInWall) makeGhost(3, !!snap?.base.length);   // (a tower in a wall is its top alone: switch the ghost's look)
  const gh = ghost!;
  if (snap) { gx = Math.round(snap.x - lv.ox); gy = Math.round(snap.z - lv.oz); grot = snap.rot; code = w.can_place_replacing(selectedKind, gx, gy, snap.idx); }
  else if (selectedKind === 22) code = -3;
  const x = lv.ox + gx, z = lv.oz + gy, d = defs[selectedKind];
  if (snap) snapGhost.setSpans(snap.spans.map(sp => ({ ...sp, ok: code === 0 })), snap.look, snap.base, code === 0); else snapGhost.clear();
  blockRings.forEach(r => (r.visible = false));
  if ((code === -3 || code === -17) && !snap) {
    const blockers = w.placement_obstructions(selectedKind, gx, gy);
    for (let i = 0; i < blockers.length && i / 3 < blockRings.length; i += 3) {
      const ring = blockRings[i / 3]; ring.set(blockers[i], blockers[i + 1], blockers[i + 2]); ring.visible = true;
    }
  }
  const pad = !NOPAD.has(selectedKind) && !shore;
  const h = pad || shore || OVER_WATER_KINDS.has(selectedKind)
    ? w.placement_height(selectedKind, x, z, grot)
    : terrain.heightAt(x, z, true);
  const showPad = pad && (code === 0 || code === -6);
  const key = `${selectedKind}:${x}:${z}:${h}:${showPad}`;
  if (key !== previewKey) { previewKey = key; if (showPad) terrain.setPreview(x, z, d.r * 1.15 + 0.5, h); else terrain.clearPreview(); }
  if (selectedKind === 35) (ghost.userData.model as BuildingModel).fitPortPier(x, z, grot, h, (x, z) => terrain.heightAt(x, z, true));
  else if (shore) (ghost.userData.model as BuildingModel).fitShore(h - w.shore_water_height(x, z, grot));
  if (isEarthwork(selectedKind)) {
    const ground = document.getElementById('lh-ground');
    if (ground) ground.textContent = `Ground here: ${w.height_at(x, z).toFixed(1)}`;
    levelDisc.visible = earthworkH >= 0 && code === 0;
    if (levelDisc.visible) {
      levelDisc.position.set(x, earthworkH + 0.08, z); levelDisc.scale.setScalar(1.2);
      (levelDisc.material as THREE.MeshBasicMaterial).color.setHex(selectedKind === 33 ? 0x5fb3ff : 0xffa940);
    }
  }
  gh.visible = true; gh.position.set(x, h, z); gh.rotation.y = grot * Math.PI / 4; covGhost({ x, z });
  { const di = selectedKind !== 23 ? door_info(selectedKind, 0) : null; showAnchors(`${selectedKind}:${x}:${z}:${grot}:${code}`, Array.from(w.node_preview(selectedKind, 0, x, z, grot & 7)), di ? doorInWorld(di, x, z, grot) : null, code === 0); }
  ghostRing.visible = true; ghostRing.position.set(x, h + 0.14, z); if (selectedKind === 23) { ghostRing.scale.set(2.4, 1, 7.4); ghostRing.rotation.y = grot * Math.PI / 4; } else { ghostRing.scale.setScalar(d.r * 1.05); ghostRing.rotation.y = 0; }   // (a drawbridge's outline is long: it covers the whole deck)
  builderRangeRing.visible = selectedKind === 20; builderRangeRing.position.set(x, h + 0.12, z); builderRangeRing.scale.setScalar(70);
  if (code !== ghostCode) {
    ghostCode = code;
    ghost.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh) { const mm = m.material as THREE.MeshStandardMaterial; mm.emissive.setHex(code === 0 ? 0x22cc55 : 0xdd2a1a); mm.emissiveIntensity = code === 0 ? 0.32 : 0.55; } });
    (ghostRing.material as THREE.MeshBasicMaterial).color.setHex(code === 0 ? 0x66ff88 : 0xff6655);
    ui.hint(code === 0 ? placeHint(selectedKind) : placementError(selectedKind, code), code !== 0);
  }
}

/** Touch has no Shift or Ctrl: while this is on, a tap adds a building or an army to the selection (or takes it out) instead of replacing it. */
let touchMulti = false;
function setTouchMulti(on: boolean) { touchMulti = on; document.getElementById('touch-multi')!.setAttribute('aria-pressed', String(on)); }
function showTouchTools() {
  document.getElementById('touch-tools')!.hidden = selectedKind === null;
  const somethingSelected = selectedIdx !== null || multiSel.length > 0 || selectedDet !== null || (coCtl?.selected.length ?? 0) > 0;
  document.getElementById('touch-select')!.hidden = !touchInput || selectedKind !== null || (!somethingSelected && !touchMulti);
  if (selectedKind !== null && touchMulti) setTouchMulti(false);
  document.getElementById('touch-tools')!.classList.toggle('touch-active', touchInput);
  const path = selectedKind === 37 || (selectedKind !== null && !!PEN_SPACING[selectedKind] && penShape === 'path');
  document.getElementById('touch-finish')!.hidden = !path;
  document.getElementById('touch-undo')!.hidden = !path;
  const rotate = document.getElementById('touch-rotate')!;
  const build = document.getElementById('touch-build') as HTMLButtonElement;
  build.hidden = !touchInput || path || (selectedKind !== null && !!PEN_SPACING[selectedKind] && isFigure(penShape));
  build.disabled = !touchPlacement || (selectedKind === PLANT_TOOL ? false : selectedKind === LEVEL_TOOL ? levelCode !== 0 : ghostCode !== 0);
  rotate.hidden = path && selectedKind !== 24;
  rotate.textContent = selectedKind === LEVEL_TOOL || selectedKind === PLANT_TOOL || selectedKind === PAINT_TOOL ? 'Size' : selectedKind === 24 ? 'Width' : 'Rotate';
}

function touchPlacementEvent() {
  if (!touchPlacement) return null;
  const { x, z } = touchPlacement;
  const p = new THREE.Vector3(x, terrain.heightAt(x, z, true), z).project(rig.cam);
  const rect = cachedRect(ui.canvas);
  return { clientX: rect.left + (p.x + 1) * rect.width / 2, clientY: rect.top + (1 - p.y) * rect.height / 2 };
}

function touchPreviewHit(e: { clientX: number; clientY: number }) {
  let p = touchPlacementEvent();
  if (p && ghost?.visible) {
    const at = ghost.position.clone().project(rig.cam), rect = cachedRect(ui.canvas);
    p = { clientX: rect.left + (at.x + 1) * rect.width / 2, clientY: rect.top + (1 - at.y) * rect.height / 2 };
  }
  return p !== null && Math.hypot(p.clientX - e.clientX, p.clientY - e.clientY) < 48;
}

function previewTouchPlacement(e: { clientX: number; clientY: number }) {
  const hit = terrain.pick(pointerRay(e).ray);
  if (!hit) return;
  touchPlacement = { x: hit.x, z: hit.z };
  placedPointer = null;
  updateGhost(e); showTouchTools();
}

function finishStroke() {
  if (selectedKind === 37 && roadPts.length >= 2) { roadCommit(); return true; }
  if (selectedKind !== null && penShape === 'path' && penPath.length >= 2) {
    penCommit(selectedKind, { pts: [...penPath], closed: false }); penReset(); return true;
  }
  return false;
}

function undoStroke() {
  if (selectedKind === 37 && roadPts.length) { roadPts.pop(); if (!roadPts.length) roadSnapped = [false, false]; roadPreview(null); return true; }
  if (penShape === 'path' && penPath.length) { penPath.pop(); if (!penPath.length) penPreview.clear(); return true; }
  return false;
}

/** Rotate goes round in 8 steps one way; held down, it steps back the other way (so one step too far costs a hold, not seven taps). */
function rotateTool(dir: 1 | -1 = 1) {
  if (selectedKind === PAINT_TOOL) { paintTool.nextSize(); ui.hint(placeHint(PAINT_TOOL)); return; }
  if (selectedKind === PLANT_TOOL) { plantR = plantR >= 8 ? 2 : plantR + 2; ui.hint(placeHint(PLANT_TOOL)); const e = touchPlacementEvent(); if (e) updateGhost(e); return; }
  if (selectedKind === LEVEL_TOOL) { setLevelRadius(nextLevelSize(levelR)); const e = touchPlacementEvent(); if (e) updateGhost(e); showTouchTools(); return; }
  rot = (rot + dir + 8) % 8;
  if (selectedKind === 24) { moatWidth = rot; ui.hint(placeHint(24)); }
  ghostCode = 99; previewKey = '';
  const e = touchPlacementEvent() ?? lastGhostE;
  if (e && selectedKind !== null) updateGhost(e);
  showTouchTools();
}

function buildAtPointer(e: { clientX: number; clientY: number }) {
  if (selectedKind === null) return;
  const hit = terrain.pick(pointerRay(e).ray); if (!hit) return;
  const dx = Math.round(hit.x - lv.ox), dy = Math.round(hit.z - lv.oz), kind = selectedKind;
  const t = kind === 22 || kind === 3 ? wallSnap(kind, hit.x, hit.z) : null;
  if (kind === 22 && !t) { ui.hint('Click a wall piece to put the gate in', true); sound.error(); return; }
  if (t) {   // a gate, or a tower dropped onto a wall run: it replaces the wall piece there (checked first, as it would stand with the piece gone)
    const gx = Math.round(t.x - lv.ox), gy = Math.round(t.z - lv.oz), wallRot = lv.world.buildings_flat()[t.idx * 10 + 4];
    const check = lv.world.can_place_replacing(kind, gx, gy, t.idx);
    if (check !== 0) { placedPointer = null; ghostCode = 99; updateGhost(e); ui.hint(placementError(kind, check), true); sound.error(); return; }
    if (!lv.world.demolish(t.idx)) { ui.hint(PLACE_ERRORS[-104], true); sound.error(); return; }   // (no demolishing during a battle)
    commit({ op: 'demolish', idx: t.idx });
    const gres = lv.world.place(kind, gx, gy, t.rot);
    if (gres >= 0) { commit({ op: 'place', kind, x: gx, y: gy, rot: t.rot }); if (kind === 22) autoBridge(gx, gy); } else if (lv.world.place(2, gx, gy, wallRot) >= 0) commit({ op: 'place', kind: 2, x: gx, y: gy, rot: wallRot });
    ghostCode = 99; previewKey = ''; wallSnapCache = null; afterLocalChange(); if (gres >= 0) { touchPlacement = null; placedPointer = { dx, dy }; hidePlacementGhost(); placedFx(kind, lv.ox + gx, lv.oz + gy); ui.hint(placeHint(kind)); } else ui.hint(placementError(kind, gres), true);
    return;
  }
  const { code, dx: px, dy: py, rot: prot } = buildingTarget(kind, dx, dy);
  const manual = isEarthwork(kind) && earthworkH >= 0;
  const res = code !== 0 ? code : manual ? lv.world.place_earthwork(kind, px, py, prot, earthworkH) : lv.world.place(kind, px, py, prot);
  if (res >= 0) {
    const cmd = { op: 'place' as const, kind, x: px, y: py, rot: prot };
    commit(manual ? { ...cmd, h: earthworkH } : cmd);
    touchPlacement = null; placedPointer = { dx, dy }; hidePlacementGhost(); ui.hint(placeHint(kind));
    afterLocalChange(res); placedFx(kind, lv.ox + px, lv.oz + py); showTouchTools();
  }
  else { placedPointer = null; ghostCode = 99; updateGhost(e); ui.hint(placementError(kind, res), true); sound.error(); }

}

/** A fingertip covers about 40 CSS pixels: when the exact ray misses, a tap still picks the building whose centre is drawn within this many pixels of it. */
const TOUCH_PICK_PIXELS = 28;
function buildingNearTap(e: { clientX: number; clientY: number }): number | null {
  const f = lv.world.buildings_flat(), v = new THREE.Vector3(), rect = cachedRect(ui.canvas), out: { i: number; sx: number; sy: number }[] = [];
  for (let o = 0; o + 9 < f.length; o += 10) {
    v.set(f[o + 2], terrain.heightAt(f[o + 2], f[o + 3], true) + 1.5, f[o + 3]).project(rig.cam);
    if (v.z < 1 && Math.abs(v.x) <= 1 && Math.abs(v.y) <= 1) out.push({ i: o / 10, sx: rect.left + (v.x + 1) * rect.width / 2, sy: rect.top + (1 - v.y) * rect.height / 2 });
  }
  return nearestWithin(out, e.clientX, e.clientY, TOUCH_PICK_PIXELS)?.i ?? null;
}

function bindInput() {
  const cv = ui.canvas;
  // touch: hold a finger still for half a second to open the action menu (or send the selected armies). A ring fills under the finger meanwhile, and the menu
  // opens while the finger is still down, so a hold is never mistaken for a slow tap.
  let pressRing: HTMLElement | null = null;   // made on the first hold, so nothing is added to the page for mouse players
  let press: { timer: ReturnType<typeof setTimeout>; id: number; x: number; y: number } | null = null;
  const cancelPress = () => { if (press) { clearTimeout(press.timer); press = null; } if (pressRing) { pressRing.hidden = true; pressRing.classList.remove('go'); } };
  const startPress = (e: PointerEvent) => {
    cancelPress();
    if (!pressRing) { pressRing = document.createElement('div'); pressRing.id = 'press-ring'; pressRing.hidden = true; document.body.appendChild(pressRing); }
    pressRing.style.left = `${e.clientX}px`; pressRing.style.top = `${e.clientY}px`; pressRing.hidden = false;
    void pressRing.offsetWidth; pressRing.classList.add('go');   // (re)start the fill animation
    press = { id: e.pointerId, x: e.clientX, y: e.clientY, timer: setTimeout(() => {
      const ok = press?.id === e.pointerId && down?.id === e.pointerId && !rig.touchConsumed;
      cancelPress();
      if (!ok) return;
      try { navigator.vibrate?.(12); } catch { /* no vibration (iPhone, iPad) */ }
      dropStroke();
      // in a battle with companies selected (touch audit T14): the held finger may now drag a line for them to form up along, as a right-drag does with a mouse.
      // The map stops panning under it; lifting without dragging does what a long-press always did (march there, or the menu).
      if (coCtl.wantsRight() && !pendingBattleOrder) { touchLine = e.pointerId; rig.touchHold = true; coCtl.rightDown(terrain.pick(pointerRay(e).ray), e.clientX, e.clientY); return; }
      contextAction(e);
    }, 500) };
  };
  let touchLine: number | null = null;
  const endTouchLine = (e: PointerEvent, give: boolean) => {
    touchLine = null; rig.touchHold = false;
    if (!give) { coCtl.dropLine(); return; }
    if (!coCtl.rightUp()) contextAction(e);   // held still: the long-press's usual action
  };
  document.getElementById('touch-multi')!.onclick = () => { setTouchMulti(!touchMulti); showTouchTools(); };
  let movingTouchPreview = false;
  let down: { x: number; y: number; id: number; at: number } | null = null, hoverT = 0, routeT = 0;
  { // Rotate: a tap turns one way, a hold (400 ms) turns back the other way
    const btn = document.getElementById('touch-rotate')!;
    let held: ReturnType<typeof setTimeout> | null = null, fired = false;
    btn.onpointerdown = () => { fired = false; if (held) clearTimeout(held); held = setTimeout(() => { held = null; fired = true; rotateTool(-1); }, 400); };
    btn.onpointerup = btn.onpointercancel = btn.onpointerleave = () => { if (held) { clearTimeout(held); held = null; } };
    btn.onclick = () => { if (fired) { fired = false; return; } rotateTool(1); };
  }
  document.getElementById('touch-build')!.onclick = () => {
    const e = touchPlacementEvent();
    if (!e || selectedKind === null) return;
    updateGhost(e);
    if (selectedKind === PLANT_TOOL) { plantClick(e); touchPlacement = null; hidePlacementGhost(); }
    else if (selectedKind === LEVEL_TOOL) { levelClick(e); touchPlacement = null; hidePlacementGhost(); }
    else buildAtPointer(e);
    showTouchTools();
  };
  document.getElementById('touch-finish')!.onclick = () => { if (!finishStroke()) ui.hint('Tap at least two points to finish the path.', true); };
  document.getElementById('touch-undo')!.onclick = undoStroke;
  document.getElementById('touch-cancel')!.onclick = () => selectKind(null);
  const dropStroke = () => { down = null; penStart = null; wallTools.end(); paintTool.cancel(); if (penShape !== 'path') penPreview.clear(); ui.selBox(null); };
  const cancelPointer = (e: PointerEvent) => { if (press?.id === e.pointerId) cancelPress(); if (down?.id === e.pointerId) dropStroke(); if (touchLine === e.pointerId) endTouchLine(e, false); };
  cv.addEventListener('pointercancel', cancelPointer); cv.addEventListener('lostpointercapture', cancelPointer);
  cv.addEventListener('pointerleave', cancelMarchPreview);
  cv.addEventListener('pointerdown', e => {
    movingTouchPreview = fingerLike(e) && touchPreviewHit(e);
    touchInput = fingerLike(e); showTouchTools();
    cancelMarchPreview();
    if (fingerLike(e) && rig.touchConsumed) { cancelPress(); dropStroke(); return; }
    if (e.button === 2 && !fingerLike(e) && coCtl.wantsRight()) { coCtl.rightDown(terrain.pick(pointerRay(e).ray), e.clientX, e.clientY); dropStroke(); try { cv.setPointerCapture(e.pointerId); } catch { /* not capturable */ } return; }   // companies selected: a right-drag draws their line
    if (e.button !== 0) { dropStroke(); return; }   // any other button (the right one turns the camera) abandons a selection or pen stroke: it must never carry on under a camera drag
    down = { x: e.clientX, y: e.clientY, id: e.pointerId, at: performance.now() };
    if (fingerLike(e) && selectedKind === null && !pendingBattleOrder && !movingTouchPreview && !wallBrush()) startPress(e);   // (with the wall designer open a press paints: no long-press menu)
    try { cv.setPointerCapture(e.pointerId); } catch { /* not capturable */ }
    if (selectedKind === PAINT_TOOL && !e.shiftKey) { paintTool.down(e); return; }
    if (wallBrush() && selectedKind === null && !pendingBattleOrder) {   // the wall designer: a stroke starts on the piece under the pointer
      const h = terrain.pick(pointerRay(e).ray), at = pickBuilding(pointerRay(e));
      wallTools.begin(h?.x ?? null, h?.z ?? null, at, e.shiftKey);
      return;
    }
    if (!e.shiftKey && selectedKind !== null && PEN_SPACING[selectedKind] && penShape !== 'path') { const h = terrain.pick(pointerRay(e).ray); penStart = h ? { x: h.x, z: h.z } : null; }
  });
  cv.addEventListener('pointermove', e => {
    if (touchLine !== null) {
      if (rig.touchConsumed) endTouchLine(e, false);   // a second finger: the map gesture wins
      else if (e.pointerId === touchLine) { coCtl.rightMove(terrain.pick(pointerRay(e).ray), e.clientX, e.clientY); return; }
    }
    if (press && (e.pointerId !== press.id || rig.touchConsumed || Math.hypot(e.clientX - press.x, e.clientY - press.y) > TOUCH_DRAG_PIXELS)) cancelPress();
    if (fingerLike(e) && rig.touchConsumed) { if (down) dropStroke(); return; }
    if (movingTouchPreview && down && fingerLike(e)) { previewTouchPlacement(e); return; }
    if (e.buttons & 2 && !fingerLike(e) && coCtl.wantsRight()) { coCtl.rightMove(terrain.pick(pointerRay(e).ray), e.clientX, e.clientY); return; }
    if (wallTools.painting && (e.buttons & 1)) {   // dragging the wall brush (a mouse, or one finger: the camera leaves a one-finger drag to the brush): every piece passed over since the last move
      const h = terrain.pick(pointerRay(e).ray);
      if (h) wallTools.drag(h.x, h.z, (x0, z0, x1, z1) => piecesAlong(lv.world.buildings_flat(), x0, z0, x1, z1));
      if (wallBrush()?.id === 'stairs') stairHover(pickBuilding(pointerRay(e)), e.shiftKey);   // (along a drag: the flight on the piece under the pointer, until the stroke builds it)
      return;
    }
    if (!fingerLike(e) && down && e.buttons === 1 && selectedKind === null && !e.shiftKey && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 6) ui.selBox({ x0: down.x, y0: down.y, x1: e.clientX, y1: e.clientY });
    if (pendingBattleOrder) { cv.style.cursor = 'crosshair'; return; }
    if (selectedKind === PAINT_TOOL) { if (paintTool.dragging && (e.buttons & 1)) paintTool.move(e); else paintTool.hover(e); return; }
    updateGhost(e);
    if (selectedKind !== null && PEN_SPACING[selectedKind]) {   // the pen: preview a stroke being dragged, or the next stretch of a path
      const dragging = penStart && (e.buttons & 1) && down && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 8, walking = penShape === 'path' && penPath.length > 0 && !e.buttons;
      if (dragging || walking) {
        const h = terrain.pick(pointerRay(e).ray), o = h ? penOutline(penStart, { x: h.x, z: h.z }, e.altKey) : null;
        if (o) { penPreviewUpdate(selectedKind, o); if (ghost) ghost.visible = false; if (ghostRing) ghostRing.visible = false; if (levelDisc) levelDisc.visible = false; anchorGhost?.hide(); anchorKey = ''; }
      }
    }
    if (selectedDet !== null && selectedKind === null && performance.now() - routeT > 140 && !e.buttons) {   // preview the route under the cursor
      routeT = performance.now(); const hit = terrain.pick(pointerRay(e).ray);
      if (hit) queueMarchPreview(selectedDet, hit.x, hit.z);
      else cancelMarchPreview();
    }
    if (selectedKind === null && performance.now() - hoverT > 90 && !e.buttons) {
      hoverT = performance.now();
      const r = pointerRay(e), armyId = pickArmy(e, r);
      const idx = armyId === null ? pickBuilding(r) : null; covHover(idx);
      stairHover(wallBrush() ? idx : null, e.shiftKey);
      let hit: { r: Rival; i: number } | null = null;
      if (idx === null && armyId === null) for (const rival of rivals.values()) { const i = rival.village.pick(r); if (i !== null) { hit = { r: rival, i }; break; } }
      const campInfo = armyId !== null ? campText(armyId) : null;
      if (armyId !== null && campInfo) { ui.tip(`<b>Camp of Army ${armyId}</b><small>${campInfo} · click to select the army</small>`, e.clientX, e.clientY); cv.style.cursor = 'pointer'; }
      else if (armyId !== null) { const u = detUnits(armyId), n = u ? u.reduce((a, b) => a + b, 0) : 0; ui.tip(`<b>Army ${armyId}</b><small>${n} soldiers · click to select · Shift+click adds · double-click selects every army in view</small>`, e.clientX, e.clientY); cv.style.cursor = 'pointer'; }
      else if (idx !== null && wallBrush()) {   // the wall designer: what the brush would do to the piece under the pointer
        const w = lv.world, f = w.buildings_flat(), b = wallBrush()!, st = wallTools.preview(idx, e.shiftKey)!;
        ui.tip(`<b>${b.name}</b><small>${tierName(f[idx * 10], f[idx * 10 + 1])} · ${st.act === 'skip' ? st.why : e.shiftKey ? 'click to take it away' : st.act === 'upgrade' ? `click to raise to stone (${st.times} upgrade${st.times === 1 ? '' : 's'})` : st.act === 'garrison' ? `click to post a crossbowman (${w.garrison_flat()[idx] ?? 0} of ${w.garrison_cap(idx)})` : 'click to add'}</small>${e.shiftKey ? '' : brushCostHtml(st, idx)}`, e.clientX, e.clientY);
        cv.style.cursor = st.act === 'skip' ? 'not-allowed' : 'crosshair';
      }
      else if (idx !== null) { const f = lv.world.buildings_flat(), o = idx * 10; ui.tip(`<b>${tierName(f[o], f[o + 1])}</b><small>${defs[f[o]].name} · ${STATUS[f[o + 6]]}</small>`, e.clientX, e.clientY); cv.style.cursor = 'pointer'; }
      else if (hit) { const f = hit.r.village.world.buildings_flat(), o = hit.i * 10; ui.tip(`<b>${esc(hit.r.name)}: ${tierName(f[o], f[o + 1])}</b><small>${defs[f[o]].name} · click to open the Army tab</small>`, e.clientX, e.clientY); cv.style.cursor = 'pointer'; }
      else { const place = placeUnder(r); if (place) { ui.tip(placeTip(place), e.clientX, e.clientY); cv.style.cursor = 'pointer'; } else { ui.tip(null); cv.style.cursor = multiDets.length ? 'crosshair' : 'default'; } }   // with armies selected the ground is where they are sent
    }
  });
  cv.addEventListener('pointerleave', () => { ui.tip(null); covHover(null); });
  cv.addEventListener('pointerup', e => {
    if (touchLine === e.pointerId) { endTouchLine(e, true); dropStroke(); return; }
    if (press?.id === e.pointerId) cancelPress();
    if (e.button !== 0 || down?.id !== e.pointerId) return;
    const touch = fingerLike(e);
    if (touch && rig.touchConsumed) { dropStroke(); return; }
    const d0 = down, moved = Math.hypot(e.clientX - down.x, e.clientY - down.y); down = null;
    if (selectedKind === PAINT_TOOL) { paintTool.up(e); return; }
    if (wallTools.painting) { wallTools.end(); return; }
    const tap = moved <= (touch ? TOUCH_DRAG_PIXELS : 5);
    if (touch && movingTouchPreview && !tap) { penStart = null; penPreview.clear(); showTouchTools(); return; }
    if (tap && (pendingBattleOrder || (touch && selectedKind === null && performance.now() - d0.at >= 500))) { dropStroke(); contextAction(e); return; }
    if (penStart && selectedKind !== null) {
      const a = penStart; penStart = null; penPreview.clear();
      if (moved > 8) { const h = terrain.pick(pointerRay(e).ray), o = h ? penOutline(a, { x: h.x, z: h.z }, e.altKey) : null; if (o) penCommit(selectedKind, o); ghostCode = 99; previewKey = ''; ui.hint(placeHint(selectedKind)); return; }
      if (isFigure(penShape)) { ui.hint('Press and drag to draw the figure', true); return; }
    }
    if (zoneIdx !== null && tap) { zoneClick(e); return; }
    if (rallyPick !== null && tap) { rallyClick(e); return; }
    if (selectedKind === PLANT_TOOL && tap) { if (touch) previewTouchPlacement(e); else plantClick(e); return; }
    if (selectedKind === LEVEL_TOOL && tap) { if (touch) previewTouchPlacement(e); else levelClick(e); return; }
    if (selectedKind === 37 && tap) { const h = terrain.pick(pointerRay(e).ray); if (h) roadClick(h.x, h.z); return; }
    if (selectedKind !== null && PEN_SPACING[selectedKind] && penShape === 'path' && tap) {   // a click adds a corner; a quick second click, or a click on the first corner, builds
      const h = terrain.pick(pointerRay(e).ray); if (!h) return;
      const p = { x: h.x, z: h.z }, now = performance.now(), last = penPath[penPath.length - 1];
      if (closesPath(penPath, p, 3.5)) { penCommit(selectedKind, { pts: [...penPath], closed: true }); penReset(); }
      else if (last && now - penLastClick < 350 && Math.hypot(p.x - last.x, p.z - last.z) < 4) { if (penPath.length >= 2) penCommit(selectedKind, { pts: [...penPath], closed: false }); penReset(); }
      else penPath.push(penPath.length && !e.altKey ? snap45(last, p) : p);
      penLastClick = now; ui.hint(placeHint(selectedKind)); return;
    }
    if (!tap) { ui.selBox(null); if (!touch && moved > 8 && selectedKind === null && !e.shiftKey && !coCtl.box(d0.x, d0.y, e.clientX, e.clientY, e.ctrlKey)) boxSelect(d0.x, d0.y, e.clientX, e.clientY, e.ctrlKey); return; }
    if (selectedKind !== null) {
      if (touch) { previewTouchPlacement(e); return; }
      buildAtPointer(e);
    } else {
      if (coCtl.tap(terrain.pick(pointerRay(e).ray), e.shiftKey || e.ctrlKey || (touch && touchMulti))) { if (touch) showTouchTools(); return; }   // (Select more adds companies on touch too: T14)   // in a battle: a company (or where a waiting company order goes)
      const det = pickArmy(e);
      if (det !== null) {
        const now = performance.now();
        if (now - lastArmyClick.t < 350 && lastArmyClick.id === det) { const all = [...new Set([det, ...armiesOnScreen().map(a => a.id)])]; selectDets(all); ui.toast(`${all.length} armies selected.`, 'info'); lastArmyClick = { t: 0, id: -1 }; return; }   // double-click: every army on the screen
        lastArmyClick = { t: now, id: det };
        const camp = pickedPart === 'tent' || pickedPart === 'trough' ? campText(det) : null;
        if (e.shiftKey || e.ctrlKey || (touch && touchMulti)) selectDets(multiDets.includes(det) ? multiDets.filter(i => i !== det) : [...multiDets, det]); else selectDet(det);   // Shift or Ctrl (or Select more on touch): add to the selection, or take out
        showTouchTools();
        if (camp) ui.toast(`Camp of Army ${det}: ${camp}.`, 'info');
        return;
      }
      let idx = pickBuilding(pointerRay(e));
      if (idx === null) { const ri = lv.ruins.pick(pointerRay(e)); if (ri !== null) { selectRuin(ri); return; } }
      if (idx === null && touch) idx = buildingNearTap(e);   // a fingertip that just missed a small building
      if (idx !== null) { if (e.shiftKey || e.ctrlKey || (touch && touchMulti)) toggleMulti(idx); else selectBuilding(idx); showTouchTools(); return; }
      else for (const r of rivals.values()) if (r.village.pick(ray) !== null) { openEmbassy(); ui.toast(`${r.name}'s village — pick it in the Embassy's Diplomacy tab to trade, talk or march on it.`, 'info'); return; }
      if (idx === null) { const place = placeUnder(pointerRay(e)); if (place) { selectPlace({ x: place.x, z: place.z }); showTouchTools(); return; } }
      if (idx === null && !(touch && touchMulti)) { selectBuilding(null); selectRuin(null); selectPlace(null); if (selectedDet !== null) selectDet(null); }   // (while Select more is on, a tap on empty ground keeps the selection)
      showTouchTools();
    }
  });
  function contextAction(e: PointerEvent) {
    if (pendingBattleOrder) {
      const hit = terrain.pick(pointerRay(e).ray);
      if (!hit) return;
      const order = pendingBattleOrder;
      setPendingBattleOrder(null);
      if (!sendBattleOrder(order, hit.x, hit.z)) ui.toast('The order could not be issued.', 'bad');
      return;
    }
    if (selectedKind === null && coCtl.context(terrain.pick(pointerRay(e).ray))) return;   // companies selected: march there, or attack the company clicked
    if (selectedKind === 37 && roadPts.length) { roadPts.pop(); if (roadPts.length === 0) roadSnapped = [false, false]; roadHover(e); return; }   // right-click takes the last road point back
    if (selectedKind !== null) { selectKind(null); return; }                // right-click puts the building down again
    if (multiDets.length) {                                                 // armies selected: send them there, spread out a little
      const hit = terrain.pick(pointerRay(e).ray);
      const place = hit ? placeUnder(pointerRay(e)) : null;
      if (place && !place.done) void sendToPlace(multiDets.slice(), place);   // right-click on a wild place: the armies march there and go in
      else if (hit && reinforcementPoint(hit.x, hit.z)) void orderArmies(multiDets.slice(), orderDefend);   // right-click on the raiders: the army goes to meet them
      else if (hit) {
        const ids = multiDets.slice();
        const leader = e.ctrlKey ? lv.field.position(ids[0]) : null;
        void orderArmies(ids, (id, index) => {
          const goal = marchDestination(hit, index, leader, lv.field.position(id));
          return orderMarch(id, goal.x, goal.z);
        });
      }
      return;
    }
    openContext(e);
  }
  cv.addEventListener('pointerup', e => { if (!fingerLike(e) && e.button === 2) { if (coCtl.rightUp()) return; if (!rig.moved || coCtl.wantsRight()) contextAction(e); } });
  addEventListener('keydown', e => {
    if (ui.captureKey(e)) return;                                   // rebinding a key in the help screen
    if (wallBrush() && (e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'z' && !(e.target as HTMLElement)?.matches?.('input,textarea,select')) { e.preventDefault(); wallTools.undo(); return; }   // (the wall designer's undo: the one Ctrl shortcut the game takes)
    if (e.ctrlKey || e.metaKey || e.altKey) return;                 // browser shortcuts (Ctrl+F, Ctrl+R...) are not game commands
    if (pendingBattleOrder && !e.defaultPrevented && keys.actionOf(e) === 'cancel' && (e.target as HTMLElement)?.id === 'battle-group') { setPendingBattleOrder(null); return; }
    const target = e.target as HTMLElement;
    if (e.defaultPrevented || target?.matches?.('input,textarea,select')) return;
    if (target?.closest?.('#pane-build') && ['Tab', 'Enter', ' '].includes(e.key)) return;
    const n = digitOf(e);
    if (n !== null && wallBrush()) { wallTools.pick(n - 1); return; }   // (with the wall designer open the digits pick its brushes)
    if (n !== null) { const kind = ui.hotkeyKind(n - 1); if (kind !== null) { ui.setTab('build'); selectKind(kind); } return; }
    switch (keys.actionOf(e)) {
      case 'penFinish': if (finishStroke()) e.preventDefault(); break;
      case 'penUndo': if (wallBrush()) { wallTools.undo(); e.preventDefault(); } else if (undoStroke()) e.preventDefault(); break;
      case 'cancel': if (pendingBattleOrder) setPendingBattleOrder(null); else if (wallTools.close()) { /* the wall designer closed */ } else if (coCtl.cancel()) { /* a company order or selection let go */ } else if (cmdScreen?.active) toggleBattleView(); else if (rig.following) rig.stopFollowing(); else if (roadPts.length) roadReset(); else if (penPath.length) penReset(); else if (selectedKind !== null) selectKind(null); else if (selectedDet !== null) selectDet(null); else selectBuilding(null); break;
      case 'rotateBuilding': rotateTool(); break;
      case 'focusBuild': if (ui.focusBuildSearch()) e.preventDefault(); break;
      case 'deposits': toggleResources(); break;
      case 'coverage': toggleCoverage(); break;
      case 'pause': e.preventDefault(); setSpeed(speed === 0 || watch.review ? 1 : 0); break;
      case 'perf': e.preventDefault(); perf.toggle(); break;
      case 'help': e.preventDefault(); ui.openSettings('controls'); break;
      case 'toggleLedger': ui.toggleLedger(); break;
      case 'nextArmy': { e.preventDefault(); const ids = lv.field.ids(); if (ids.length) { const i = ids.indexOf(selectedDet ?? -1); const id = ids[(i + 1) % ids.length], p = lv.field.position(id); selectDet(id); if (p) rig.focus(p.x, p.z); } break; }
      case 'haltArmy': multiDets.slice().forEach(id => detAction('halt', id)); break;
      case 'coHold': coCtl.act('hold'); break;
      case 'coHoldFire': coCtl.act('holdfire'); break;
      case 'coDoubleRank': coCtl.act('double'); break;
      case 'recallArmy': void orderArmies(multiDets.slice(), orderRecall); break;
      case 'mergeArmies': if (multiDets.length > 1) mergeSelected(multiDets.slice()); else if (selectedDet !== null) detAction('merge', selectedDet); break;
      case 'splitPace': multiDets.slice().forEach(id => detAction('pace', id)); break;
      case 'commandScreen': if (!e.repeat) toggleBattleView(); break;
      case 'fullMap': ui.toggleMap(); break;
      case 'fullscreen': e.preventDefault(); toggleFullscreen(); break;
      case 'photo': e.preventDefault(); void import('./photo').then(({ togglePhotoMode }) => togglePhotoMode(renderer.domElement, () => perf.render(renderer, drawScene), t => ui.toast(t, 'info'), {
        phase: () => photoPhase ?? lastPhase, setPhase: p => { photoPhase = p; lastPhase = -1; },
        blur: () => post.miniatureOn, setBlur: on => { const s = settings(); post.configure({ ambientOcclusion: s.ambientOcclusion, glow: s.glow, miniature: on ?? s.miniature }); },
      })).catch(() => ui.toast('Photo mode could not be loaded. Reload the page to get the latest version.', 'bad')); break;
      case 'musterAll': { const a = Array.from(lv.world.army()).slice(0, 6); if (a.some(n => n > 0)) doMuster(a, true); else if (lv.field.ids().length) selectDets(lv.field.ids()); else ui.toast('There are no soldiers available to muster.', 'info'); break; }
      case 'toggleMinimap': ui.toggleMinimap(); break;
      default: break;
    }
  });
}

/** The deposit a mine, quarry or clay pit works: how much is left, how long it lasts at this rate, or that it lies dormant and how far it has regrown. */
function depositHtml(idx: number): string {
  const bd = parseBuildingDeposit(lv.world.building_deposit(idx)); if (!bd) return '';
  const p = depositPanel(bd);
  return `<div><div class="eyebrow">Deposit · ${p.headline}</div><div class="bar ${bd.asleep ? 'red' : ''}"><i style="width:${p.fill}%"></i></div><p class="muted">${p.detail}</p></div>`;
}
// ---------- deposits overlay ----------
function buildDepositLabels() {
  const raw = deposits.raw;
  for (let i = 0; i < raw.length; i += 5) {
    const el = document.createElement('div'); el.className = 'lbl dep'; el.hidden = true;
    el.innerHTML = `${icon(DEPOSIT[raw[i]].icon, 18)}<span>${DEPOSIT[raw[i]].name}</span>`; ui.labels.appendChild(el); depLabels.push(el);
    el.style.pointerEvents = 'auto'; el.style.cursor = 'pointer'; el.title = 'Click twice to clear this deposit off the land (40 wood, 10 tools)';
    const idx = i / 5; let armed = 0;
    el.onclick = e => {   // the first click asks, the second (within 4 seconds) clears it
      e.stopPropagation();
      if (performance.now() - armed > 4000) { armed = performance.now(); ui.toast('Click the label again to clear this deposit (40 wood, 10 tools).', 'info'); return; }
      armed = 0; const code = lv.world.clear_deposit(idx);
      if (code === 0) {
        commit({ op: 'clear', idx }); sound.click(); ui.toast('The deposit is cleared away.', 'good');
        deposits.sync(lv.world.deposits_flat(), lv.world.deposits_asleep());
        forestDirtyFlag = true; afterLocalChange();
      }
      else ui.toast(code === -6 ? 'Clearing takes 40 wood and 10 tools.' : code === -4 ? 'A mine or quarry is working it.' : code === -2 ? 'It lies outside your border.' : 'Nothing to clear.', 'bad');
    };
  }
}
function toggleResources() { showDeposits = !showDeposits; ui.setResourcesToggle(showDeposits); if (!showDeposits) depLabels.forEach(l => (l.hidden = true)); }
const vtmp = new THREE.Vector3();
function updateLabels() {
  if (followedVillager !== null) {
    const person = lv.people.villager(followedVillager);
    if (person && !lv.people.hidden) {
      vtmp.set(person.x, terrain.walkAt(person.x, person.z) + 2 * person.scale, person.z).project(rig.cam);
      ui.moveFollowMarker((vtmp.x + 1) * viewW() / 2, (1 - vtmp.y) * viewH() / 2, vtmp.z < 1 && Math.abs(vtmp.x) < 1 && Math.abs(vtmp.y) < 1);
    } else ui.moveFollowMarker(0, 0, false);
  }
  if (!showDeposits) return;
  const { flat, asleep } = depositsNow(lv.world);
  for (let i = 0; i < Math.min(depLabels.length, flat.length / 5); i++) {
    const x = flat[i * 5 + 1], z = flat[i * 5 + 2], rem = flat[i * 5 + 3];
    vtmp.set(x, terrain.heightAt(x, z) + 3.2, z).project(rig.cam);
    const on = vtmp.z < 1 && Math.abs(vtmp.x) < 1.05 && Math.abs(vtmp.y) < 1.05 && Math.hypot(x - rig.target.x, z - rig.target.z) < 210;
    const el = depLabels[i], hide = !on || flat[i * 5 + 4] <= 0;
    if (el.hidden !== hide) el.hidden = hide;
    if (hide) continue;
    // moved with a transform (no layout), and the text, class and tooltip are written only when they change, not every frame
    el.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px, ${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%, -100%)`;
    const dormant = asleep[i] === 1, text = depositLabel(DEPOSIT[flat[i * 5]].name, { rem, max: flat[i * 5 + 4], asleep: dormant });
    if (el.dataset.t !== text) { el.dataset.t = text; (el.firstElementChild as HTMLElement).textContent = text; }
    if (el.dataset.a !== String(dormant)) {
      el.dataset.a = String(dormant); el.classList.toggle('dormant', dormant);
      el.title = dormant ? 'Dormant, recovering. It wakes by itself once it has regrown. Click twice to clear it off the land (40 wood, 10 tools)' : 'Click twice to clear this deposit off the land (40 wood, 10 tools)';
    }
  }
}

// ---------- performance monitor ----------
/** Every village in the world, yours first. The array is reused between calls (it was rebuilt several times a frame): `villagesChanged()` drops it when a rival joins or leaves. */
let villageList: Village[] | null = null, villageViews: VillageView[] | null = null;
function allVillages() { return villageList ??= [lv, ...[...rivals.values()].map(r => r.village), ...(royal ? [royal] : [])]; }
const villagesChanged = () => { villageList = null; villageViews = null; };
const allViews = () => villageViews ??= allVillages().map(v => v.view);
function setupPerf() {
  perf = new Perf(document.body);
  perf.attachGpu(renderer.getContext() as WebGL2RenderingContext);
  const vis = (get: () => THREE.Object3D[]) => (on: boolean) => get().forEach(o => (o.visible = on));
  const layer = (get: () => THREE.Object3D[]) => (on: boolean) => get().forEach(o => o.traverse(c => c.layers.set(on ? 0 : 31)));
  perf.setContext(() => { const s = settings(); return { version: VERSION, gpu: rendererName(), softwareRendering, quality: s.quality, shadows: s.shadows, pixelCap: s.pixelCap, drawDistance: s.drawDistance, antialias: s.antialias, fpsCap: effectiveFpsCap(), fpsCapChosen: s.fpsCap, autoCap30, adaptive: s.adaptive, resolutionScale: +resScale.toFixed(2), pixelRatio: renderer.getPixelRatio() }; });
  perf.setLayers([
    { name: 'Terrain', set: vis(() => [terrain.mesh]) },
    { name: 'Water', set: vis(() => [terrain.water, terrain.riverWater]) },
    { name: 'Trees', set: on => { forest.group.visible = on && settings().trees && !showroom; atmo.invalidateShadows(); } },
    { name: 'Buildings', set: vis(() => allVillages().flatMap(v => [v.view.root, v.view.batchRoot, v.walls.group, v.ruins.group])) },
    { name: 'Village paths', set: vis(() => allVillages().map(v => v.paths.group)) },
    { name: 'People and soldiers', set: vis(() => [crowd.group, ...allVillages().map(v => v.army.group)]) },
    { name: 'Animals', set: vis(() => [wildlife.group]) },
    { name: 'Fire, smoke and arrows', set: on => { fx.group.visible = effects.group.visible = on && settings().particles; } },
    { name: 'Shadows', set: on => { atmo.sun.castShadow = on && settings().shadows > 0; atmo.invalidateShadows(); } },
    { name: 'Sky', set: vis(() => [atmo.sky]) },
    // (these set their own visibility every frame, so the profiler takes them off the camera's layer instead)
    { name: 'Grass tufts', set: layer(() => grass ? [grass.mesh] : []) },
    { name: 'Birds', set: layer(() => birds ? [birds.mesh] : []) },
    { name: 'Falling leaves', set: layer(() => leaves ? [leaves.mesh] : []) },
    { name: 'Rain', set: layer(() => rain ? [rain.mesh] : []) },
    { name: 'Morning mist', set: layer(() => [mist.group]) },
    { name: 'Cloud shadows', set: on => { cloudLayer = on; } },
    { name: 'Worn paths (tracking)', set: on => { wearLayer = on; } },
  ]);
}

/** A title over every town hall: whose it is, and how grand it has grown. */
function updateHallLabels(all: Village[]) {
  for (const v of all) {
    let el = hallLabels.get(v.key);
    if (!el) { el = document.createElement('div'); el.className = 'lbl hall'; ui.labels.appendChild(el); hallLabels.set(v.key, el); }
    const { x: hx, z: hz, tier } = v.hall;
    vtmp.set(hx, terrain.heightAt(hx, hz) + 7 + tier * 3.5, hz).project(rig.cam);
    const on = vtmp.z < 1 && Math.abs(vtmp.x) < 1 && Math.abs(vtmp.y) < 1 && rig.dist > 28;
    el.hidden = !on; if (!on) continue;
    el.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px, ${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%, -100%)`;
    const key = `${v.mine}|${tier}|${v.name}`;   // the label's HTML (icon included) is rebuilt only when one of these changes, not every frame
    if (el.dataset.k !== key) { el.dataset.k = key; el.innerHTML = `${icon(v.mine ? 'castle' : 'attack', 18)}<b>${esc(v.name)}</b><span>${tierName(15, tier).toUpperCase()}</span>`; }
  }
}

/** Every village in view as the procession renderer wants it, and the Crown: carts and envoys to the king (tag -1) take the king's road to the royal city, and so do
 *  your soldiers on his campaign (`summonsJourneys`), out and home again. */
function travellerVillages(): TVillage[] {
  const mk = (v: Village, key: string, tag: number, name: string, mine: boolean): TVillage => ({ key, tag, name, mine, x: v.ox, z: v.oz, radius: v.radius, color: v.army.friend, world: v.world });
  const me = mk(lv, 'me', myTag(), myName, true), w = lv.world;
  me.world = { tick: () => w.tick(), journeys_flat: () => [...w.journeys_flat(), ...summonsJourneys(false)], link_points: (x, y) => w.link_points(x, y), walk_route: (a, b, c, d) => w.walk_route(a, b, c, d) };
  const crown: TVillage = { key: 'crown', tag: CROWN_TAG, name: 'the Crown', mine: false, x: 2300, z: 0, radius: 270, color: ROYAL_COLOR, roadFrom: crownRoadFrom,
    world: { tick: () => w.tick(), journeys_flat: () => [...summonsJourneys(true), ...punitiveJourneys()], link_points: () => [], walk_route: () => [] } };
  return [me, ...[...rivals.values()].map(r => mk(r.village, r.key, tagOf(r.key), r.name, false)), crown];
}
/** Your soldiers on the Crown's campaign as journeys (kind JK.SUMMONS): marching out to the royal city (`home` false) or coming home from it (`home` true). */
function summonsJourneys(home: boolean): number[] {
  const f = lv.world.crown_service_flat(), out: number[] = [], me = myTag();
  for (let i = 0; i + 3 < f.length; i += 4) {
    const set = f[i], back = f[i + 1], road = Math.max(1, f[i + 2]), n = f[i + 3];
    if (home) out.push(JK.SUMMONS, me, n, 0, 0, back - road, back); else out.push(JK.SUMMONS, CROWN_TAG, n, 0, 0, set, set + road);
  }
  return out;
}
/** The way from a village to the royal city: the army's way over the old land to where the king's road leaves it (planned once on the shared map), then the king's road
 *  over the land bridge and the royal bridge to the west gate, and on to the keep. (The core times a cart by the same road: crown.rs `crown_distance`.) */
let royalRoad: number[] | null = null;
function crownRoadFrom(from: TVillage): number[] {
  // overland, straight to the head of the king's road (the core counts that leg as the straight distance x 1.15: crown.rs `crown_distance`), then the road itself. (An
  // army's route to the head is a second or more of work: not worth a stall in a frame for a procession.)
  royalRoad ??= Array.from(World.royal_road_flat(seedBig));
  return [from.x, from.z, ...royalRoad.slice(0, -4), 2300, 0];   // (the last four numbers are the royal bridge's deck)
}

/** The Royal March and the royal city, after the page has loaded (in every game, single player and multiplayer alike: the city is the same on every page). First the
 *  March's ground (the land east of the old map: until then it is sea), then the city's world, laid out by the rules (World.new_royal_city), drawn like any village. */
async function setupRoyal() {
  if (royal) return;
  const t0 = performance.now();
  const east = await collectInSlices(NV, (a, b) => terrain_land_rows(seedBig, EAST_X0, -HALF, EAST_COLS, STEP, a, b), 8, {});
  terrain.loadEast(east); minimap.paintBase(terrain); bigMap.paintBase(terrain);
  const t1 = performance.now(); await nextFrame();
  const w = (await loadRoyal()) ?? World.new_royal_city(seedBig);   // (a siege under way was saved with the village: see saveRoyal)
  if (lv.world.crown_war_flat()[8]) w.royal_set_king(myTag());   // (we took the crown: the city is ours)
  const t2 = performance.now();
  const v = new Village(w, 'crown', ROYAL_NAME, false, shared, ROYAL_COLOR);
  // its buildings' models are made a slice at a time (they are many: made all at once they held the page for seconds); the full sync at the end then finds them all made
  const f = w.buildings_flat(), opts = w.options_flat(), hp = w.building_health(), n = f.length / 10;
  for (let k = 0; k < n; k += 80) { v.view.sync(f.subarray(0, Math.min(n, k + 80) * 10), shared.radii, hp, opts); await nextFrame(); }
  v.onReport = onRoyalReport;
  royal = v; villagesChanged(); refreshTerrain(w);
  v.syncFull(); v.markCaughtUp();
  forestDirtyFlag = true; atmo.invalidateShadows(); updatePeers();
  console.info(`The Royal March: ground ${Math.round(t1 - t0)} ms, the royal city's world ${Math.round(t2 - t1)} ms, drawn ${Math.round(performance.now() - t2)} ms (${w.building_count()} buildings).`);
}

// ---------- the siege of the Crown (siege_crown.rs; docs/FEUDAL-PLAN.md "Phase 2c as built") ----------
// The royal city is a world on every page: an army that goes against it fights there, a ring at a time, as an army fights a village whose owner is away. The village's own
// world only records what any attack records (the soldiers who left, `crown` kind 3; those who came back, `return` with SIEGE_TAG) and how the siege ended (`crown` kind 4).
// In a game with other players each besieges their own copy of the city: what one does to it is not seen by the others (docs/MULTIPLAYER.md).
const SIEGE_TAG = -2;
const STAGE_NAMES = ['the outer bridge wall', 'the inner bridge wall', 'the bridge-head fort', 'the outer wall', 'the inner wall', 'the castle', 'the keep'];
/** Field armies marching on the royal city: they go in when they stop before the ring in front. */
const crownMarch = new Set<number>();
let crownChoosing = false, crownGrace = 0, royalFighting = false, royalLimits: number[] | null = null;
const royalSaveKey = () => saveKey() + ':royal';

/** Is one of our field armies standing before the ring in front (a siege camp: no repairs while it stays), or on the king's road (the reserve refills half as fast)? */
function royalCampRoad(): [boolean, boolean] {
  if (!royal) return [false, false];
  const lim = royalLimits ??= Array.from(World.royal_limits()), front = royal.world.royal_front(-1), f = lv.world.det_flat(), road = royalRoad ??= Array.from(World.royal_road_flat(seedBig));
  let camp = false, onRoad = false;
  for (let o = 0; o < f.length; o += 17) {
    const x = f[o + 1], z = f[o + 2];
    if (Math.hypot(x - front[0], z - front[1]) < lim[0]) camp = true;
    if (!onRoad && x > 1000) for (let i = 0; i + 3 < road.length; i += 2) {
      const ax = road[i], az = road[i + 1], dx = road[i + 2] - ax, dz = road[i + 3] - az, l2 = dx * dx + dz * dz || 1, t = Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / l2));
      if (Math.hypot(ax + dx * t - x, az + dz * t - z) < lim[1]) { onRoad = true; break; }
    }
  }
  return [camp, onRoad];
}

/** The royal city's tick, with the village's: the fight there, the next wave, and in quiet times its repairs. Then our armies before its walls go in, and a siege that nobody keeps up is lost. */
function observedMonarch(): { tag: number; name: string } | undefined {
  let monarch = lv.world.crown_is_king() ? { tag: myTag(), name: myName } : undefined;
  for (const r of rivals.values()) {
    if (r.loading || r.broken || r.forked || !r.versionOk || !r.village.world.crown_is_king()) continue;
    const tag = tagOf(r.key);
    if (!monarch || tag < monarch.tag) monarch = { tag, name: r.name };
  }
  return monarch;
}

function stepRoyal() {
  const v = royal; if (!v || replay?.target === lv) return;
  const w = v.world, own = lv.world, [camp, road] = royalCampRoad();
  const siegeOpen = own.crown_siege_open(), holder = w.royal_holder();
  if (!pveMode && holder >= 0 && !w.battle_active() && !siegeOpen && Number(own.tick()) % 10 === 0) {
    const monarch = observedMonarch();
    if (monarch && holder !== monarch.tag) {
      w.royal_set_king(monarch.tag); v.afterTick(); saveRoyal();
    }
  }
  w.royal_watch(camp, road); w.royal_step();
  const ev = w.take_events(), ours = w.battle_active() && w.battle_tag() === myTag();
  for (let i = 0; i + 3 < ev.length; i += 4) if (ev[i] === 31 && ev[i + 1] === 23 && ours) { const e = EVENT_TEXT(ev[i], ev[i + 1], ev[i + 2]); ui.log(e.text, e.tone, Number(own.tick())); ui.toast(e.text, e.tone); }
  const fighting = w.battle_active();
  if (fighting || royalFighting || Number(w.tick()) % 15 === 0) v.afterTick();
  royalFighting = fighting;
  checkCrownArrivals();

  if (own.loyalist_round()) return;
  if (w.royal_holder() === -1) {
    crownGrace = 0;
    if (own.crown_siege_open()) {
      // The report callback can be lost when a captive-city checkpoint is restored.
      if (!crownChoosing && !watch.away && !document.hidden && !modals.isOpen('confirm')) void chooseCrownOutcome();
    } else {
      w.royal_resolve(own.crown_is_king() ? 2 : 1, myTag());
      v.afterTick(); saveRoyal();
    }
  } else if (own.crown_siege_open() && !fighting && !camp && !crownMarch.size && !crownChoosing) {
    if (++crownGrace > 30) endSiege(0);
  } else crownGrace = 0;
}

/** Armies that reached the ring in front go in (their soldiers leave our field: `crown` kind 3); one that stopped elsewhere forgets the errand. */
function checkCrownArrivals() {
  if (!royal || !crownMarch.size) return;
  const f = lv.world.det_flat(), front = royal.world.royal_front(-1);
  for (const id of [...crownMarch]) {
    let o = -1; for (let k = 0; k < f.length; k += 17) if (f[k] === id) { o = k; break; }
    if (o < 0) { crownMarch.delete(id); continue; }
    if (pendingArmyOrders.has(id)) continue;
    const st = f[o + 8]; if (st !== 0 && st !== 5) continue;
    if (Math.hypot(f[o + 1] - front[0], f[o + 2] - front[1]) > 40) {
      crownMarch.delete(id); ui.toast(`Army ${id} stopped short of the royal city.`, 'info'); continue;
    }
    if (lv.world.battle_active()) continue;
    crownMarch.delete(id);
    crownGoIn(id);
  }
}
/** Field army `id` goes in against the ring in front (it stands before it). */
function crownGoIn(id: number) {
  if (!royal || royal.world.royal_holder() !== 0) return;
  const u = Array.from(lv.world.crown_assault(id));
  if (!u.some(n => n > 0)) return;
  commit({ op: 'crown', kind: 3, idx: id });
  const code = royal.world.royal_assault(Uint32Array.from(u), myTag(), lv.world.military_tech());
  if (code < 0) { lv.world.return_refused_army_from(SIEGE_TAG, Uint32Array.from(u)); void commit({ op: 'return', kind: 1, units: u, tag: SIEGE_TAG }); ui.toast(code === -2 ? 'The royal city has no king to fight for now.' : 'The royal city cannot be attacked just now. Your army comes home.', 'info'); }
  else { royal.afterTick(); ui.toast(code === 1 ? 'More of your soldiers join the assault on the royal city.' : `Your army storms ${STAGE_NAMES[royal.world.royal_status()[0]] ?? 'the royal city'}!`, 'good'); }
  afterLocalChange(); updateHud();
}

/** The assault is over: our survivors come home (as from any attack), and either the king is taken (the victor chooses), the siege goes on (a camp stands), or it is lost. */
function onRoyalReport(rep: number[]) {
  if (!royal || rep[2] !== myTag()) return;
  const surv = rep.slice(6, 12), none = RES.map(() => 0), back = surv.reduce((a, b) => a + b, 0);
  lv.world.return_army_from(SIEGE_TAG, Uint32Array.from(surv), Int32Array.from(none));
  void commit({ op: 'return', units: surv, loot: none, tag: SIEGE_TAG });
  const st = royal.world.royal_status();
  ui.log(`The assault on the royal city is over: ${back} of your soldiers come home; the Crown lost ${rep[4]} men.`, 'info', Number(lv.world.tick()));
  if (st[1]) { saveRoyal(); return; }
  if (royalCampRoad()[0] || crownMarch.size) ui.toast(`The assault failed at ${STAGE_NAMES[st[0]] ?? 'the walls'}, but your siege camp holds: no repairs while it stands. Send more soldiers.`, 'info');
  else endSiege(0);
  updateHud();
}

/** The keep has fallen and the king is ours: a ransom (the Crown restored, nothing asked for a year), or a claim to the crown. */
async function chooseCrownOutcome() {
  crownChoosing = true;
  try {
    const ransom = `${RANSOM_TEXT}. The Crown is restored: it asks nothing of you for a year and thinks of you as if nothing had happened.`;
    const eligible = pveMode || (lv.world.feudal_crown_eligible() && [...rivals.values()]
      .filter(r => r.village.world.liege_tag() === myTag() && feudalBond(lv.world, tagOf(r.key))?.[1] === 0
        && r.village.world.realm_flat()[4] >= 2).length >= 2);
    const crown = eligible && await ui.confirm(`The keep has fallen: the king is your prisoner. Take a ransom (${ransom}) or take the crown: your village rules the realm, the Crown asks nothing more and the royal city pays you its income every day.`, 'Take the crown', 'The king is taken', 'Take the ransom');
    if (!eligible) ui.toast(`The king pays his ransom: ${ransom}. A multiplayer claimant needs the title of Duke, three vassals, and at least two Counts among them.`, 'good');
    // Rank or vassalage can change while the confirmation is open.
    if (!endSiege(crown ? 2 : 1) && crown) endSiege(1);
  } finally { crownChoosing = false; }
}
const RANSOM_TEXT = '3000 coin, 2000 grain, 600 iron, 800 stone and 200 tools, by cart';

/** The siege ends (`crown` kind 4): 0 lost, 1 a ransom, 2 the crown. The royal city is told too. */
function endSiege(outcome: number): boolean {
  const claim = !pveMode && outcome === 2;
  if ((claim ? lv.world.feudal_claim_crown() : lv.world.crown_siege_end(outcome)) !== 0) return false;
  commit(claim ? { op: 'crown', kind: 6 } : { op: 'crown', kind: 4, x: outcome });
  if (claim) ui.toast('The royalist armies march. Hold your village against two waves to secure the crown.', 'info');
  if (royal && outcome > 0 && !claim) { royal.world.royal_resolve(outcome, myTag()); royal.afterTick(); }
  crownGrace = 0; saveRoyal(); afterLocalChange(); updateHud(); updateSelection();
  return true;
}

/** The selected armies march on the royal city, after a warning: this is rebellion against one's liege. */
async function marchOnCrown(ids: number[], ask = true): Promise<number> {
  if (!requireRealm('siege')) return 0;
  if (!royal) { ui.toast('The royal city is still being built on this page. Try again in a moment.', 'info'); return 0; }
  const cw = lv.world.crown_war_flat(), st = royal.world.royal_status();
  if (cw[8]) { ui.toast('You are the king: the royal city is yours.', 'info'); return 0; }
  if (st[1] || st[2]) { ui.toast('The royal city has no king to fight for now.', 'info'); return 0; }
  if (!ids.length) { ui.toast('Select a field army first (form one at the barracks), then send it against the royal city.', 'info'); return 0; }
  if (lv.world.battle_active()) { ui.toast('You cannot march while your own village is under attack.', 'bad'); return 0; }
  if (ask && !cw[0]) {
    const lawful = cw[11] === 1;
    const ok = await ui.confirm(`Marching on the royal city is rebellion against your liege. ${lawful ? 'You defied the king first: it is war, not felony.' : '<b>Without a defiance in force it is felony: your honour falls by 25</b> and every village hears of it.'} The Crown's opinion of you collapses at once. The city is fought ring by ring (two bridge walls, the bridge-head fort, the outer and inner walls, the castle, the keep), each defended by its own garrison (${STAGE_GARRISON_TOTAL} men in all, with ${st[4]} more in reserve) coming out in waves. After about three minutes without a fight it repairs itself, unless an army of yours camps before the ring in front. If the siege fails the Crown's opinion falls to -60 and its punitive army marches on your village.`, 'March on the king', 'Rebellion', 'Stay loyal');
    if (!ok) return 0;
  }
  const front = royal.world.royal_front(-1);
  const sent = await orderArmies(ids, async (id, i) => { const ok = await orderMarch(id, front[0] - i * 6, front[1] + (i % 2 ? 6 : -6) * Math.ceil(i / 2)); if (ok) crownMarch.add(id); return ok; });
  if (sent) ui.toast(sent > 1 ? `${sent} armies march on the royal city. They storm ${STAGE_NAMES[st[0]]} when they arrive.` : `Your army marches on the royal city. It storms ${STAGE_NAMES[st[0]]} when it arrives.`, 'bad');
  return sent;
}
let STAGE_GARRISON_TOTAL = 0;

/** The war with the Crown on the Crown card: the punitive army, the siege and its rings, the attack. */
function crownWarHtml(): string {
  const cw = Array.from(lv.world.crown_war_flat()), [open, on, left, men, pg, pi, pc, paused, king, outcome, sieges] = cw;
  const round = lv.world.loyalist_round();
  let h = round ? `<p><b>Royalist resistance · wave ${round} of 2</b>. Defend your village to secure the crown.</p>` : '';
  if (on && round) h += `<p>${men} loyalists arrive in ${Math.max(1, Math.ceil(left / DAY_TICKS))} day(s).</p>`;
  if (on && !round) h += `<p><b class="bad">The Crown's punitive army (${men} men) is on the king's road: it reaches you in ${Math.max(1, Math.ceil(left / DAY_TICKS))} day${left > DAY_TICKS ? 's' : ''}.</b> Pay what is owed and a fine to turn it back.</p><div class="btnrow"><button class="pbtn primary" data-act="crown:turnback">Pay ${goodsList([pg, pi, pc])} to turn it back</button></div>`;
  const monarch = !pveMode ? observedMonarch() : undefined;
  if (monarch && monarch.tag !== myTag()) return h + `<p><b>${esc(monarch.name)} holds the royal city.</b></p>`;
  if (king) return h + '<p><b>You are the king.</b> The Crown asks nothing of you; the royal city pays you its income every day.</p>';
  if (!realmOpen('siege') && !open && !round) return h + realmPreview('siege');
  if (paused) h += `<p>The ransomed Crown asks nothing of you for ${paused} more day${paused === 1 ? '' : 's'}.</p>`;
  const st = royal ? Array.from(royal.world.royal_status()) : [];
  if (st.length) {
    const [stage, captive, , reserve, cap, state, quiet, road, bodies, fieldMen, waves, ruins, damaged] = st, gar = st.slice(16, 23), full = st.slice(23, 30);
    STAGE_GARRISON_TOTAL = full.reduce((a, b) => a + b, 0);
    const where = captive ? 'the keep has fallen: the king is taken' : `in front: <b>${STAGE_NAMES[stage] ?? 'the keep'}</b> (${stage + 1} of 7), ${gar[Math.min(6, stage)]} of ${full[Math.min(6, stage)]} men behind its gate`;
    const mood = state === 3 ? `<b class="bad">under assault</b>: ${fieldMen} men in ${bodies} ranks on the field, wave ${waves}` : state === 2 ? '<b>under siege</b>: your camp stands before the ring, nothing is repaired' : state === 4 ? `quiet for now: repairs begin in ${Math.ceil(quiet / 30)} min unless a camp stands` : state === 1 ? `<b>repairing</b>${damaged ? `: ${damaged} damaged works` : ''}${ruins ? `, ${ruins} ruins to rebuild` : ''}, the garrisons refilled from the reserve` : 'whole and fully manned';
    h += `<p>The royal city: ${where}. ${mood}. Reserve ${reserve} of ${cap}${road ? ' (your army on the king\'s road halves its refill)' : ''}. Rings behind: ${gar.slice(stage + 1).map((g, i) => `${STAGE_NAMES[stage + 1 + i]} ${g}`).join(', ') || 'none'}.</p>`;
    if (!captive && realmOpen('siege')) h += `<div class="btnrow"><button class="pbtn ${open ? 'primary' : ''}" data-act="crown:attack" title="Send the selected field armies against the royal city">${open ? 'Send more armies against it' : 'March on the royal city…'}</button></div>`;
  }
  if (open) h += '<p class="muted">A siege is open: keep an army camped before the ring in front, or the siege is lost.</p>';
  else if (outcome) h += `<p class="muted">Your last siege: ${['', 'lost', 'the king paid a ransom', 'you took the crown'][outcome]} (${sieges} assault${sieges === 1 ? '' : 's'} in all).</p>`;
  return h ? `<h3>War with the Crown</h3>${h}` : '';
}
const goodsList = (v: number[]) => v.map((n, i) => n > 0 ? `${resIcon(CROWN_TRIBUTE_GOODS[i])}${n}` : '').filter(Boolean).join(' ') || 'nothing';

/** The punitive army on the king's road, as a procession from the royal city to our village (JK.PUNITIVE). */
function punitiveJourneys(): number[] {
  const cw = lv.world.crown_war_flat();
  return cw[1] ? [JK.PUNITIVE, myTag(), cw[3], 0, 0, cw[12], cw[12] + cw[13]] : [];
}

/** What the agent reads of the siege (agent.ts `crown_siege`). */
function crownSiegeInfo(): Record<string, unknown> {
  const cw = Array.from(lv.world.crown_war_flat()), st = royal ? Array.from(royal.world.royal_status()) : [];
  return {
    siege_open: cw[0] === 1, war_lawful_now: cw[11] === 1, king: cw[8] === 1, last_outcome: ['none', 'lost', 'ransom', 'crown'][cw[9]], assaults: cw[10], quiet_days_after_ransom: cw[7],
    punitive_army: cw[1] ? { men: cw[3], ticks_left: cw[2], price_to_turn_back: { grain: cw[4], iron: cw[5], gold: cw[6] } } : null,
    royal_city: st.length ? { ring_in_front: STAGE_NAMES[st[0]] ?? 'none (the keep has fallen)', ring: st[0], king_captive: st[1] === 1, reserve: st[3], reserve_cap: st[4], state: ['quiet', 'repairing', 'under siege (camp)', 'under assault', 'waiting for quiet'][st[5]], ticks_until_repairs: st[6], road_held: st[7] === 1, royal_men_on_field: st[9], waves: st[10], ruins: st[11], damaged: st[12], garrison: st.slice(16, 23), full_garrison: st.slice(23, 30), front: { x: st[13], z: st[14] } } : null,
  };
}

/** The royal city as it stands, kept with the save when it is not as built (a siege under way, a ring fallen, men lost). */
function saveRoyal() {
  if (!royal || replay?.target === lv) return;
  try {
    const w = royal.world, st = w.royal_status(), pristine = !w.battle_active() && st[0] === 0 && st[3] === st[4] && st.slice(16, 23).every((g, i) => g === st[23 + i]) && st[11] === 0 && st[12] === 0;
    if (pristine) { void deleteCheckpoint(royalSaveKey()); return; }
    const bytes = w.snapshot();
    void saveCheckpoint(royalSaveKey(), { meta: { rules: myRules, v: SYNC_PROTOCOL, site: -1, cmds: 0, lastCmd: '', tick: Number(w.tick()), savedAt: Date.now(), hash: String(w.state_hash()), sum: checksum(bytes) }, bytes });
  } catch { /* storage full: the city is rebuilt whole on the next load */ }
}
/** The saved royal city, if it was saved by these rules and reads back as it was. */
async function loadRoyal(): Promise<World | null> {
  const cp = await loadCheckpoint(royalSaveKey());
  if (!cp || cp.meta.rules !== myRules || cp.meta.v !== SYNC_PROTOCOL || checksum(cp.bytes) !== cp.meta.sum) return null;
  try { const w = world_restore(cp.bytes); if (!w) return null; if (String(w.state_hash()) !== cp.meta.hash || !w.royal_status().length) { w.free(); return null; } return w; } catch { return null; }
}

/** A small caption floating over each procession on the road: what it is and between whom. */
const journeyLabels = new Map<string, HTMLElement>();
function updateJourneyLabels() {
  const live = new Set<string>();
  for (const l of travellers.labels()) {
    let el = journeyLabels.get(l.id);
    if (!el) { el = document.createElement('div'); el.className = 'lbl jr'; ui.labels.appendChild(el); journeyLabels.set(l.id, el); }
    live.add(l.id);
    vtmp.set(l.x, l.y, l.z).project(rig.cam);
    const on = vtmp.z < 1 && Math.abs(vtmp.x) < 1 && Math.abs(vtmp.y) < 1 && rig.dist < 220;
    el.hidden = !on; if (!on) continue;
    el.style.transform = `translate(${Math.round((vtmp.x * 0.5 + 0.5) * viewW())}px, ${Math.round((-vtmp.y * 0.5 + 0.5) * viewH())}px) translate(-50%, -100%)`;
    if (el.textContent !== l.text) { el.textContent = l.text; el.dataset.kind = String(l.kind); }
  }
  for (const [id, el] of [...journeyLabels]) if (!live.has(id)) { el.remove(); journeyLabels.delete(id); }
}

// ---------- main loop ----------
let worldShips: WorldShips | null = null;
let travellers!: Travellers;
let tideLevel = 0;   // the water rises and falls a little, slowly
let noteT = 0, sCount = 0, sT = 0, fireBuf = new Float32Array(256);
const effectView = new EffectView();
let lastPhase = -1;   // the day phase the light was last set for
let snowOverride: number | null = null;   // (testing: a fixed amount of snow, see __game.setSnow)
let hearT = 0;
/** The hour photo mode holds the light at (photo.ts), or null for the game's clock. */
let photoPhase: number | null = null;
/** What the camera hears: the buildings round what it looks at, the water there, its height and the time of day. */
function hear() {
  const t = rig.target, h = rig.cam.position.y - t.y;
  let wet = 0; for (let r = 1; r <= 3; r++) for (let k = 0; k < 8; k++) { const a = k * Math.PI / 4 + r * 0.4; if (terrain.wetAt(t.x + Math.cos(a) * r * 9, t.z + Math.sin(a) * r * 9)) wet += 1 / 24; }
  return listen(t.x, t.z, buildingsNow(lv.world), wet, h, atmo.night, atmo.rain);
}
let autumnOverride: number | null = null;
let rainOverride: number | null = null;   // (testing: a fixed shower, see __game.setRain)   // (testing: a fixed amount of autumn, see __game.setAutumn)
let last = 0, miniT = 0, scareT = 0, scares: { x: number; z: number }[] = [];
let forestShadowVersion = -1;
/** Draw the scene: through the image effects when any is on, else straight to the screen. */
const drawScene = () => { if (post.active) post.render(); else renderer.render(scene, rig.cam); };
/** Put the display settings into effect (at start, and whenever one changes). */
function applySettings(s: Settings) {
  renderer.setPixelRatio(pixelRatio(devicePixelRatio, resScale));
  atmo.setShadows(s.shadows);
  post.configure({ ambientOcclusion: s.ambientOcclusion, glow: s.glow, miniature: s.miniature });
  forest.drawDistance = s.drawDistance; forest.detail = s.treeDetail; forest.thin = s.thinTrees; terrain.coarse = s.thinTrees; forest.group.visible = s.trees && !showroom;
  atmo.invalidateShadows();
  for (const wm of [terrain.water.material as THREE.MeshPhysicalMaterial, terrain.riverMaterial]) { const gloss = s.waterFx ? 1 : 0; if (wm.clearcoat !== gloss) { wm.clearcoat = gloss; wm.envMapIntensity = s.waterFx ? 1.8 : 0.6; wm.needsUpdate = true; } }
  fx.group.visible = effects.group.visible = s.particles;
  wildlife.group.visible = crowd.group.visible = s.crowds && !showroom;
  wildlife.setGooglyEyes(s.googlyEyes); crowd.setGooglyEyes(s.googlyEyes);
  perf.setBadge(s.showFps || perf.open);
}

// ---------- adaptive resolution: when frames run long, draw fewer pixels; when there is room again, win them back ----------
/** The browser draws WebGL on the processor (no usable graphics card): see gpucheck.ts. */
let softwareRendering = false;
let resScale = 1, slowMs = 0, busyMs = 0, resStart = -1, resLast = 0;
/** How long the main thread worked on the last frame (simulation, scripts, issuing the draws), measured at the end of `frame()`. */
let lastBusyMs = 0;
function adaptResolution(frameMs: number, now: number) {
  if (!settings().adaptive || perf.profiling) return;   // (the resolution stays put while the cost test measures)
  // smoothed over about a second of real time, whatever the frame rate: counted in frames, a computer drawing 2 frames a second took a minute to start
  // adjusting and several minutes to reach the lowest resolution, which is exactly the computer that needs it
  const k = 1 - Math.exp(-Math.min(frameMs, 1000) / 900);
  slowMs += (frameMs - slowMs) * k; busyMs += (lastBusyMs - busyMs) * k;
  if (resStart < 0) resStart = now;
  if (now - resStart < 2500 || now - resLast < 900) return;   // let things settle after loading, then adjust a little at a time
  resLast = now;
  const was = resScale;
  const budget = effectiveFpsCap() === 30 ? 34 : 17.5;
  // Fewer pixels only help when the graphics card (or, without one, the browser's software renderer) is what holds the frame back. Where the browser can time
  // the GPU, that decides. Where it cannot (Safari and so every browser on iPad and iPhone, Firefox, a software renderer), the main thread's own work tells:
  // if scripts and draw calls alone take most of the frame, it is CPU-bound and lowering the resolution only blurs the picture.
  const gpu = perf.gpuTime;
  const gpuBound = gpu !== null ? gpu > budget * 0.8 : busyMs < slowMs * 0.6;
  const gpuRoom = gpu !== null ? gpu < budget * 0.55 : false;
  const floor = softwareRendering ? 0.4 : 0.55;   // drawing on the processor, every pixel is expensive: allow a lower resolution
  const step = slowMs > budget * 2.5 ? 0.15 : 0.1;   // far too slow: come down faster
  if (slowMs > budget && gpuBound && resScale > floor) resScale = Math.max(floor, resScale - step);
  else if ((slowMs < 13 || gpuRoom) && resScale < 1) resScale = Math.min(1, resScale + 0.1);
  if (resScale !== was) renderer.setPixelRatio(pixelRatio(devicePixelRatio, resScale));
  // Frames that keep missing 60 fps arrive unevenly (16, 33, 16, 50 ms), which looks worse than a steady 30 and does twice the work. On a touch device that cannot hold
  // 60 even at the lowest resolution it can reach, or is held back by the processor (where fewer pixels do not help), settle on 30 (and try 60 again after a quiet spell, see below).
  if (!autoCap30 && isTouchDevice() && settings().fpsCap !== 30 && slowMs > 24 && (resScale <= floor + 0.001 || !gpuBound)) { slowSince ||= now; if (now - slowSince > 4000) { autoCap30 = true; slowMs = 33; slowSince = 0; capProbeAt = now + capBackoff; if (capProbing) { capBackoff = Math.min(capBackoff * 2, 300_000); capProbeAt = now + capBackoff; capProbing = false; } } }
  else if (slowMs <= 22) slowSince = 0;
  // The 30 fps limit is not for good: a slow moment (loading, a burst of building, a shadow redraw) can set it, and a device that has plenty of room afterwards deserves 60 again.
  // After a quiet spell the limit is lifted to try; if the frames are slow again it comes back, and the next try waits twice as long (up to five minutes).
  if (autoCap30 && capProbeAt && now >= capProbeAt && busyMs < 13 && slowMs < 36) { autoCap30 = false; capProbing = true; capProbeAt = 0; slowSince = 0; slowMs = 17; }
}
/** The frame rate limit in force: the player's, or 30 when the device could not keep up with 60 (see adaptResolution). */
let autoCap30 = false, slowSince = 0, capProbeAt = 0, capBackoff = 15_000, capProbing = false;
const effectiveFpsCap = () => perf.profiling ? 0 : autoCap30 ? 30 : settings().fpsCap;   // (no limit while the cost test measures the frames)

/** A handful of real point lights, moved each moment to the lanterns nearest the camera: at night they throw warm pools of light on the street.
 *
 *  Every lit material pays for every point light on every pixel, even a light at intensity 0, so the lamps and the fire light are hidden while none of them gives
 *  any light (all day, unless something burns). Hiding them changes the shaders three.js uses, so `warmUp()` compiles both versions behind the loading screen
 *  (three.js keeps every version a material has used), and switching between them later costs nothing. They are created before `warmUp()` for the same reason:
 *  created on the first frame, they forced every shader to be rebuilt just after loading. */
const lampLights: THREE.PointLight[] = [];
let lampT = 0, pointLightsOn = true, pointLightsIdle = 0;
function addLampLights() {
  if (!lampLights.length) for (let i = 0; i < touchLimits(deviceClass()).lampLights; i++) { const l = new THREE.PointLight(0xffb464, 0, 17, 1.5); scene.add(l); lampLights.push(l); }
}
function setPointLights(on: boolean) {
  pointLightsOn = on;
  for (const l of lampLights) l.visible = on;
  fx.light.visible = on;
}
/** After the lamps and fires have set their intensities for this frame: show the point lights while any of them shines, hide them once all have been dark for a
 *  couple of seconds (so a fire that flickers out and back does not switch them every frame). */
function updatePointLights(dt: number) {
  const lit = fx.light.intensity > 0 || lampLights.some(l => l.intensity > 0);
  pointLightsIdle = lit ? 0 : pointLightsIdle + dt;
  if (lit && !pointLightsOn) setPointLights(true);
  else if (!lit && pointLightsOn && pointLightsIdle > 2) setPointLights(false);
}
function lightLamps(all: Village[], now: number) {
  addLampLights();
  const k = atmo.night;
  if (k < 0.02) { for (const l of lampLights) l.intensity = 0; return; }
  if (now - lampT > 150) {   // pick the nearest lanterns a few times a second, not every frame
    lampT = now;
    const near: { x: number; z: number; d: number }[] = [];
    for (const v of all) for (const [x, z] of v.props.lamps) { const d = (x - rig.target.x) ** 2 + (z - rig.target.z) ** 2; if (d < 70 * 70) near.push({ x, z, d }); }
    near.sort((a, b) => a.d - b.d);
    lampLights.forEach((l, i) => { const q = near[i]; if (q) l.position.set(q.x, terrain.heightAt(q.x, q.z) + 2.8, q.z); l.userData.on = !!q; });
  }
  for (const l of lampLights) l.intensity = l.userData.on ? k * 26 : 0;
}

/** Animation and background timers use the same watch. A battle already committed by two players
 *  keeps running, even if one player switches tabs or tries to pause the clock. */
let bgLast = 0, frameAt = 0, sceneTime = 0, tickShown = true;
/** Bring the scene, the selection and the HUD up to the village after the ticks of one frame: once per frame, not once per tick. At high speed a frame runs several
 *  ticks, and each of these reads the whole village (buildings, health, people, walls, soldiers, the ledger); only the last state is ever shown. */
function showTicks() {
  if (tickShown) return;
  tickShown = true;
  lv.afterTick();
  updateSelection(); updateHud(); battleBanner();
}
const liveSpeed = () => lv.world.battle_active() || awayFights.size > 0 ? Math.min(speed, 1) : speed;
function runClock(dt: number, now: number) {
  if (replay?.target === lv) { acc = 0; return; }
  const wasAway = watch.away;
  watch.observe(now, document.hidden);
  if (wasAway !== watch.away) { acc = 0; renderWatch(); }
  const pace = watch.pace(liveSpeed(), livePlayerBattle());
  if (pace <= 0) { acc = 0; return; }
  acc = owe(acc, dt, pace * TICK_RATE);
  for (let due = ticksThisFrame(acc); due > 0 && acc >= 1; due--) {
    const playerBattle = livePlayerBattle();
    const wasWorking = watch.working;
    if (!playerBattle && !watch.allowStep(watchRisk)) {
      if (wasWorking) renderWatch();
      acc = 0;
      break;
    }
    acc -= 1;
    stepLocal();
    if (speed === 0 && !playerBattle) { acc = 0; break; }
    if (watch.away && !playerBattle) {
      watch.afterStep(watchRisk);
      if (!watch.working) renderWatch();
    }
    if (playerBattle && !livePlayerBattle()) { acc = 0; renderWatch(); break; }
  }
  showTicks();
}

function startBackgroundClock() {
  try {
    const src = 'setInterval(() => postMessage(0), 200);';
    const url = URL.createObjectURL(new Blob([src], { type: 'text/javascript' }));
    let w: Worker;
    try { w = new Worker(url); } finally { URL.revokeObjectURL(url); }
    w.onmessage = () => {
      const now = performance.now();
      if (now - frameAt < 400 || !lv) { bgLast = now; return; }   // frames are coming (the page is on screen): they run the clock
      const dt = Math.max(0, Math.min(0.5, (now - (bgLast || now)) / 1000)); bgLast = now;
      runClock(dt, now);
    };
  } catch { /* no workers (a locked-down browser): the village simply waits while its tab is hidden, as before */ }
}

// ---------- render on demand ----------
/** While the village is paused and nobody has touched anything for a moment, the picture cannot change (the water, the trees' sway, the people and the fires all run on
 *  the game clock, which is stopped), so drawing it 60 times a second only heats the device. Such a still scene is drawn a few times a second instead: enough to keep
 *  the selection ring pulsing, and an input brings the full rate back on the very next frame. */
let lastInputAt = 0, wasStill = false;
const perfInfo = { calls: 0, triangles: 0, geometries: 0, textures: 0 };   // one object, filled in every frame
for (const ev of ['pointerdown', 'pointermove', 'pointerup', 'keydown', 'keyup', 'wheel', 'touchstart', 'touchmove']) addEventListener(ev, () => { lastInputAt = performance.now(); }, { capture: true, passive: true });
const stillNow = (now: number) => sceneIsStill({
  paused: speed === 0 && watch.pace(liveSpeed(), livePlayerBattle()) <= 0, msSinceInput: now - lastInputAt,
  animating: !!replay || !!showroom || rig.following || followedVillager !== null || !!trackFoe || perf.profiling,
});

function frame(now: number) {
  frameAt = performance.now();
  { const cap = effectiveFpsCap(); if (cap && now - last < 1000 / cap - 2) { requestAnimationFrame(frame); return; } }   // frame rate limit
  const still = stillNow(frameAt);
  if (skipFrame(still, now - last)) { requestAnimationFrame(frame); return; }   // a still scene: skip most frames (see above)
  const dt = Math.max(0, Math.min(0.1, (now - last) / 1000)), last0 = last;
  // frames spaced out on purpose say nothing about how fast the device is: they must not lower the resolution
  adaptResolution(still || wasStill ? 16 : now - last, now); wasStill = still; last = now;   // never negative, never a big jump
  perf.start('simulation');
  if (replay) tickReplay(dt);
  runClock(clockGap(now - last0), frameAt);   // (the clock keeps real time down to 2 frames a second; the animations above stop at 0.1 s a frame)
  flushRivals(frameAt);
  const replayDt = replay?.playing ? dt : 0;
  const liveDt = watch.pace(liveSpeed(), livePlayerBattle()) > 0 ? dt : 0;
  const worldDt = replay?.target === lv ? replayDt : liveDt;
  sceneTime += worldDt;
  perf.stop('simulation');
  const all = allVillages();
  const s = settings(), drawCrowd = (s.crowds || rig.following) && !showroom;
  { // the time of day: the light follows the village clock, smoothly between ticks
    const ph = photoPhase ?? dayPhase(Number(lv.world.tick()) + (replay ? 0 : Math.min(acc, 1)));   // (photo mode can hold any hour)
    snowUniform.value = snowOverride ?? snowCover(Number(lv.world.tick()));   // snow in winter (render/snow.ts)
    autumnUniform.value = autumnOverride ?? autumnCover(Number(lv.world.tick()));   // and the leaves turn in autumn
    // showers: the light and haze follow at once (by setting the clock again), the ground gets wet in a few seconds and dries over a minute or so
    const wet = rainOverride ?? rainAt(Number(lv.world.tick()));
    if (Math.abs(wet - atmo.rain) > 0.01 || (wet === 0 && atmo.rain !== 0)) { atmo.rain = wet; lastPhase = -1; }
    wetUniform.value += (wet - wetUniform.value) * Math.min(1, dt * (wet > wetUniform.value ? 0.35 : 0.02));
    if (Math.abs(ph - lastPhase) > 0.0008 || lastPhase < 0) { lastPhase = ph; atmo.setClock(ph); forest.setLight(atmo.lightDirection, atmo.sun, atmo.hemi); setNightLight(atmo.night); post.setNight(atmo.night); for (const v of all) v.props.setNight(atmo.night); }
  }
  lightLamps(all, now);
  for (const v of all) v.people.group.visible = v.army.group.visible = drawCrowd;
  perf.start('camera + world'); rig.update(dt); rig.cam.updateMatrixWorld(true); atmo.follow(rig.target);
  terrain.animate(sceneTime, now / 1000); terrain.setLod(rig.cam.position.x, rig.cam.position.z);
  tideLevel = -0.25 + Math.sin(sceneTime * 0.09) * 0.19 + Math.sin(sceneTime * 0.031) * 0.07;
  terrain.setTide(tideLevel); worldShips?.update(worldDt, tideLevel);
  perf.stop('camera + world');
  const treeShadowRange = !s.shadows ? 0 : rig.dist <= 175 ? 135 : rig.pitch < 0.5 ? 65 : 85;
  perf.start('forest'); forest.tick(sceneTime, rig.cam.position, rig.target, treeShadowRange, rig.cam); perf.stop('forest');
  grass?.update(sceneTime, rig.target, showroom ? 0 : s.drawDistance >= 1300 ? 115 : s.drawDistance >= 750 ? 78 : 0, snowUniform.value);   // tall grass near the camera (not on Low)
  if (forestShadowVersion !== forest.shadowVersion) { forestShadowVersion = forest.shadowVersion; if (forest.group.visible) atmo.invalidateShadows(); }
  const detailRange = viewH() * 1.65 / (2 * Math.tan(THREE.MathUtils.degToRad(rig.cam.fov / 2)) * 36);
  // villagers and soldiers are only drawn near the camera target (`view` below): a village whose edge is well beyond that moves its people a few times a second, not every frame
  const crowdView = Math.max(90, rig.dist * 1.7 + 50) + 60;
  perf.start('villages (people, army)'); all.forEach(v => v.frame(v === replay?.target ? replayDt : worldDt, v === lv ? speed : 1, rig.cam.position, detailRange, drawCrowd, Math.hypot(v.ox - rig.target.x, v.oz - rig.target.z) - v.radius < crowdView)); perf.stop('villages (people, army)');
  if (worldDt > 0 && drawCrowd && wearLayer) { const wdt = Math.min(worldDt, 0.25); lv.people.forWalkers((x, z) => terrain.wear.tread(x, z, wdt)); terrain.wear.update(wdt); }   // the grass wears where your villagers walk (wear.ts)
  perf.start('animals');
  camps.update(now / 1000, rig.target.x, rig.target.z);
  deposits.cull(rig.target.x, rig.target.z, Math.max(160, rig.dist * 1.7 + 120));   // deposits far from the camera are not drawn or traversed
  if (now - scareT > 250) { scareT = now; scares = all.flatMap(v => [...v.people.positions(), ...v.army.positions()]); }
  const view = Math.max(90, rig.dist * 1.7 + 50);        // simulate and draw crowds and animals only around the camera
  wildlife.update(worldDt, scares, rig.target.x, rig.target.z, view);
  mist.update(atmo.phase, now / 1000, rig.target.x, rig.target.z, (scene.fog as THREE.FogExp2).color); if (showroom) mist.group.visible = false;
  birds?.update(Math.min(dt, 0.1), now / 1000, rig.target.x, rig.target.z, atmo.night, settings().crowds && !showroom);
  leaves?.update(now / 1000, rig.target, showroom ? 1e9 : rig.cam.position.y - rig.target.y);
  rain?.update(now / 1000, showroom ? 0 : atmo.rain, rig.target, rig.cam.position);
  perf.stop('animals');
  perf.start('crowd upload');
  travellers.update(worldDt, sceneTime, travellerVillages());
  if (drawCrowd && crowd.group.visible) {
    crowd.begin();
    all.forEach(v => v.draw(crowd, rig.target.x, rig.target.z, view, rig.cam.position, detailRange));
    worldShips?.draw(crowd, rig.target.x, rig.target.z, view);
    travellers.draw(crowd, rig.target.x, rig.target.z, view, raidWagon);
    camps.draw(crowd, rig.target.x, rig.target.z, view, now / 1000); crowd.end();
  } else travellers.draw(null, rig.target.x, rig.target.z, view, showroom ? null : raidWagon);
  perf.stop('crowd upload');
  perf.start('fire + particles');
  let nf = 0; if (fx.group.visible) for (const v of all) nf += v.fireData.length;
  if (fireBuf.length < nf) fireBuf = new Float32Array(Math.max(nf, fireBuf.length * 2));   // one buffer reused every frame
  if (nf) { let o = 0; for (const v of all) { fireBuf.set(v.fireData, o); o += v.fireData.length; } }
  const fires = fireBuf.subarray(0, nf);
  if (fx.group.visible || effects.group.visible) effectView.update(rig.cam);
  fx.update(worldDt, fires, rig.cam.position, effectView);
  updatePointLights(dt);
  effects.update(worldDt, sceneTime, allViews(), rig.target.x, rig.target.z, view, effectView);
  perf.stop('fire + particles');
  if (selRing.visible) (selRing.material as THREE.MeshBasicMaterial).opacity = 0.65 + Math.sin(now / 250) * 0.25;
  if (hlShown) { const o = 0.55 + Math.sin(now / 300) * 0.3; for (let i = 0; i < hlShown; i++) (hlRings[i].material as THREE.MeshBasicMaterial).opacity = o; }
  perf.start('labels + minimap');
  updateHallLabels(all); updateJourneyLabels();
  updateLabels(); updateCovLabels(); drawBattlefieldPins(); coCtl.frame(now, !!showroom); updateArmyPlates(); updateBossBar(); updateUnitBars(); updateFoeTrack(now); updateFoeArrow();
  let fireCount = 0, anyBattle = false;   // (plain loops: no closures or arrays built every frame)
  for (let i = 0; i < all.length; i++) { fireCount += all[i].fireData.length / 4; if (!anyBattle && all[i].world.battle_active()) anyBattle = true; }
  hearT -= dt; if (hearT <= 0) { hearT = 0.25; sound.ambience(hear()); }   // the soundscape round the camera (soundscape.ts)
  sound.update(dt, fireCount, anyBattle);
  if (now - miniT > 250) {
    miniT = now;
    const corners = [[0, 0], [1, 0], [1, 1], [0, 1]].map(([u, v]) => { ndc.set(u * 2 - 1, -(v * 2 - 1)); ray.setFromCamera(ndc, rig.cam); const p = terrain.pick(ray.ray); return p ? { x: p.x, z: p.z } : null; });
    const view = corners.every(c => c) ? (corners as { x: number; z: number }[]) : null;
    const mapV = (v: Village, color: string, name: string): MapVillage => {
      // rebuilt only when the buildings changed: it made an object for every building of every village four times a second (audit 12d)
      const f = buildingsNow(v.world), c = mapCache.get(v);
      let same = !!c && c.color === color && c.name === name && c.f.length === f.length;
      if (same) for (let i = 0; i < f.length; i++) if (c!.f[i] !== f[i]) { same = false; break; }   // (a plain loop: `every` with a closure cost more than the objects it saved)
      if (same) { c!.entry.x = v.ox; c!.entry.z = v.oz; c!.entry.r = v.radius; return c!.entry; }
      const b: MapVillage['buildings'] = []; for (let i = 0; i < f.length; i += 10) b.push({ x: f[i + 2], z: f[i + 3], r: shared.radii[f[i]], kind: f[i] });
      const entry: MapVillage = { x: v.ox, z: v.oz, r: v.radius, color, name, buildings: b }; mapCache.set(v, { f, color, name, entry }); return entry;
    };
    const villages = [mapV(lv, '#5f8fe0', myName), ...[...rivals.values()].map(r => mapV(r.village, '#e05f5f', r.name)), ...(royal ? [mapV(royal, '#e8c34a', ROYAL_NAME)] : [])];
    const armies = [lv, ...[...rivals.values()].map(r => r.village)].flatMap((v, k) => v.field.ids().map(id => ({ ...v.field.position(id)!, color: k ? '#ff8a7a' : '#8fb8ff' })));
    for (const v of allVillages()) { if (!v.world.battle_active() || v.world.battle_lair().length) continue; const c = foeCentroid(battleUnits(v.world)); if (c) armies.push({ x: c.x, z: c.z, color: '#ff2d1a' }); }   // the raiders, wherever they are
    const mo = { fog: exploredNow(lv.world), neutrals: lv.world.neutrals_flat(), villages, armies, deposits: depositsNow(lv.world).flat, showDeposits, view, target: { x: rig.target.x, z: rig.target.z } };
    minimap.draw(mo); if (ui.mapOpen()) bigMap.draw(mo);
  }
  perf.stop('labels + minimap');
  perf.start('render (CPU side)');
  atmo.animateSky(now / 1000); cloudShadows.time.value = now / 1000; cloudShadows.strength.value = cloudLayer ? 1 - atmo.night : 0;
  if (atmo.updateShadows(now, rig.target, rig.dist, drawCrowd && (speed > 0 || wildlife.visible > 0))) perf.tally('shadow redraws');
  perf.render(renderer, drawScene);
  perf.stop('render (CPU side)');
  lastBusyMs = performance.now() - frameAt;
  if (perf.open && now - noteT > 500) { noteT = now; perf.netNotes(syncNotes()); }
  if (perf.open) perf.counts({ Villagers: lv.people.count, Animals: wildlife.visible, Buildings: lv.world.building_count(), Soldiers: (now - sT > 500 ? (sT = now, sCount = lv.army.positions().length) : sCount) });   // (shown only in the open panel)
  perfInfo.calls = renderer.info.render.calls; perfInfo.triangles = renderer.info.render.triangles; perfInfo.geometries = renderer.info.memory.geometries; perfInfo.textures = renderer.info.memory.textures;
  perf.frame(now, perfInfo);
  requestAnimationFrame(frame);
}

// ---------- debugging / automated checks ----------
function debugPlace(kind: number, dx: number, dy: number, r = 0) {
  const res = lv.world.place(kind, dx, dy, r);
  if (res >= 0) { commit({ op: 'place', kind, x: dx, y: dy, rot: r }); afterLocalChange(); }
  return res;
}
if (DEBUG_HOOKS) (window as any).__game = {
  get worldShips() { return worldShips; }, wallTools, selectDets, runShowcaseVillage, startReplay, stopReplay, get replay() { return replay; }, debugPlace, runModelVillage, selectBuilding, toggleMulti, selectWallRun, selectRuin, KIND_ICON, setSpeed, selectKind, frame, updateGhost,
  get renderer() { return renderer; }, get forest() { return forest; }, get atmo() { return atmo; }, get post() { return post; }, toggleShowroom, setSnow(v: number | null) { snowOverride = v; }, setAutumn(v: number | null) { autumnOverride = v; }, setRain(v: number | null) { rainOverride = v; }, get scene() { return scene; }, get terrain() { return terrain; }, get rig() { return rig; },
  get paintTool() { return paintTool; }, syncPaint, get grass() { return grass; }, get birds() { return birds; }, get sound() { return sound; }, hear, cloudShadows,
  get perf() { return perf; }, get world() { return lv.world; }, get lv() { return lv; }, get rivals() { return rivals; }, get wildlife() { return wildlife; }, get fx() { return fx; }, get crowd() { return crowd; }, ui, afterLocalChange, refreshTerrain,
  setPhotoPhase(phase: number | null) { photoPhase = phase; lastPhase = -1; },
  captureFrame() {
    if (renderer.getContext().isContextLost()) throw new Error('The WebGL context was lost before capture');
    drawScene();
    return renderer.domElement.toDataURL('image/png');
  },
  /** (testing) run n whole ticks of the live game at once: your village and, in a PVE game, the computer's. */
  stepTicks(n: number) { for (let i = 0; i < n; i++) stepLocal(); lv.afterTick(); },
  raid(angle = 0.6, u = [8, 4, 2, 0, 0]) { const ok = lv.world.start_raid(angle, Uint32Array.from(u), 0); lv.afterTick(); return ok; },
  /** (benchmarks) Swap in a village from World.snapshot bytes, e.g. a late-game save grown by harness/latebuild.mjs. Not shared with other players. */
  loadSnapshot(bytes: Uint8Array) { const w = world_restore(bytes); if (!w) return false; w.take_shots(); w.take_events(); lv.setWorld(w); refreshTerrain(w); lv.syncFull(); lv.afterTick(); deposits.sync(w.deposits_flat(), w.deposits_asleep()); deposits.refit(); deposits.attach(w.buildings_flat()); forestDirtyFlag = true; rig.focus(w.origin_x(), w.origin_y(), 120); return true; },
};

// a tab that gave way to another tab of this browser (see giveWayToOtherTab) joins again by itself, under the same name
try {
  const resume = sessionStorage.getItem('flanders:autostart');
  if (resume) { sessionStorage.removeItem('flanders:autostart'); const r = JSON.parse(resume) as { world?: string; name?: string }; void startGame(cleanWorld(r.world), cleanName(r.name)); }
} catch { /* nothing to resume */ }
