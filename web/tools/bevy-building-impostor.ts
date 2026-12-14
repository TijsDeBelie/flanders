import * as THREE from 'three';

const EDGE = 64;

/** Render eight headings at each of two elevations into one transparent tile sheet. */
export class BuildingImpostors {
  private renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true, preserveDrawingBuffer: true });
  private stage = new THREE.Scene();
  private camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 1000);

  constructor() {
    this.renderer.setSize(EDGE, EDGE);
    this.renderer.setClearColor(0, 0);
    this.stage.add(new THREE.HemisphereLight(0xfff0da, 0x91857a, 2.0));
    const sun = new THREE.DirectionalLight(0xfff2d4, 1.65);
    sun.position.set(-5, 9, 3);
    this.stage.add(sun);
  }

  bake(model: THREE.Group): THREE.Mesh {
    const atlas = document.createElement('canvas');
    atlas.width = EDGE * 8;
    atlas.height = EDGE * 2;
    const draw = atlas.getContext('2d')!;
    const original = model.parent;
    this.stage.add(model);
    try {
      const sphere = new THREE.Box3().setFromObject(model).getBoundingSphere(new THREE.Sphere());
      const radius = Math.max(0.2, sphere.radius * 1.05);
      this.camera.left = this.camera.bottom = -radius;
      this.camera.right = this.camera.top = radius;
      this.camera.far = Math.max(50, radius * 9);
      this.camera.updateProjectionMatrix();
      for (const [row, height] of [0.20, 0.68].entries()) {
        for (let heading = 0; heading < 8; heading++) {
          const angle = heading * Math.PI / 4;
          this.camera.position.set(Math.sin(angle), height, Math.cos(angle))
            .normalize().multiplyScalar(radius * 4).add(sphere.center);
          this.camera.lookAt(sphere.center);
          this.renderer.render(this.stage, this.camera);
          draw.drawImage(this.renderer.domElement, heading * EDGE, row * EDGE);
        }
      }
      const map = new THREE.CanvasTexture(atlas);
      map.colorSpace = THREE.SRGBColorSpace;
      const material = new THREE.MeshStandardMaterial({ map, alphaTest: 0.38, side: THREE.DoubleSide });
      const card = new THREE.Mesh(new THREE.PlaneGeometry(radius * 2, radius * 2), material);
      card.position.copy(sphere.center);
      card.name = 'native-building-impostor';
      return card;
    } finally {
      this.stage.remove(model);
      original?.add(model);
    }
  }

  dispose() {
    this.renderer.dispose();
    this.renderer.forceContextLoss();
  }
}
