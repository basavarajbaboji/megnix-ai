/**
 * Voice Orb & Holographic Audio Visualizer Engine
 * 60 FPS Canvas-accelerated 3D Gyroscopic Quantum Orb with dynamic soundwave frequency bars.
 * Driven directly by Rust native audio energy (`assistant-volume-update`), TTS speech synthesis,
 * and Live Duplex state machine (IDLE, LISTENING, PROCESSING, SPEAKING).
 */

export class VoiceOrbVisualizer {
  constructor(canvasId = 'live-orb-canvas', barsContainerId = 'live-soundwave-bars') {
    this.canvas = document.getElementById(canvasId);
    this.ctx = this.canvas ? this.canvas.getContext('2d') : null;
    this.barsContainer = document.getElementById(barsContainerId);
    this.orbContainer = document.getElementById('voice-orb-stage');

    this.state = 'idle'; // idle | listening | processing | speaking | interrupted
    this.running = false;
    this.animId = null;

    // Dynamics & Physics
    this.time = 0;
    this.pulse = 0;
    this.volume = 0;
    this.targetVolume = 0;
    this.smoothVolume = 0;
    this.speakingRhythm = 0;
    this.rotationAngle = 0;

    // Gyroscopic Ring Rotations
    this.ringAngle1 = 0;
    this.ringAngle2 = 0;
    this.ringAngle3 = 0;

    // Particles & Shockwave
    this.particles = [];
    this.shockwaves = [];
    this.barCount = 24;
    this.barElements = [];

    // State Color Palettes [Primary, Glow, Accent, Ring]
    this.palettes = {
      idle: {
        core1: 'rgba(99, 102, 241, 0.85)',   // Indigo
        core2: 'rgba(6, 182, 212, 0.4)',     // Cyan
        glow: 'rgba(99, 102, 241, 0.25)',
        ring: '#6366f1',
        particles: '#818cf8',
        bars: 'linear-gradient(180deg, #818cf8, #06b6d4)'
      },
      listening: {
        core1: 'rgba(0, 245, 255, 0.95)',    // Electric Cyan
        core2: 'rgba(16, 185, 129, 0.65)',   // Emerald
        glow: 'rgba(0, 245, 255, 0.5)',
        ring: '#00f5ff',
        particles: '#5eead4',
        bars: 'linear-gradient(180deg, #00f5ff, #10b981)'
      },
      processing: {
        core1: 'rgba(168, 85, 247, 0.95)',   // Neon Violet
        core2: 'rgba(236, 72, 153, 0.7)',    // Magenta
        glow: 'rgba(168, 85, 247, 0.45)',
        ring: '#c084fc',
        particles: '#f472b6',
        bars: 'linear-gradient(180deg, #c084fc, #ec4899)'
      },
      speaking: {
        core1: 'rgba(57, 219, 128, 0.95)',   // Neon Emerald
        core2: 'rgba(0, 187, 249, 0.75)',    // Sky Azure
        glow: 'rgba(57, 219, 128, 0.5)',
        ring: '#39db80',
        particles: '#38bdf8',
        bars: 'linear-gradient(180deg, #39db80, #00bbf9)'
      },
      interrupted: {
        core1: 'rgba(239, 68, 68, 0.95)',    // Crimson Flash
        core2: 'rgba(255, 255, 255, 0.9)',
        glow: 'rgba(239, 68, 68, 0.6)',
        ring: '#ef4444',
        particles: '#ffffff',
        bars: 'linear-gradient(180deg, #ef4444, #f87171)'
      }
    };

    this.init();
  }

  init() {
    this.createSoundwaveBars();
    this.initParticles();
    this.handleResize();

    window.addEventListener('resize', () => this.handleResize());

    // Click on Orb to trigger instant shockwave and barge-in
    if (this.orbContainer) {
      this.orbContainer.addEventListener('click', (e) => {
        e.stopPropagation();
        this.triggerShockwave();
        if (typeof window.interruptLiveForDuplex === 'function') {
          window.interruptLiveForDuplex('');
        }
      });
    }
  }

  createSoundwaveBars() {
    if (!this.barsContainer) return;
    this.barsContainer.innerHTML = '';
    this.barElements = [];

    for (let i = 0; i < this.barCount; i++) {
      const bar = document.createElement('div');
      bar.className = 'soundwave-bar';
      this.barsContainer.appendChild(bar);
      this.barElements.push(bar);
    }
  }

  initParticles() {
    this.particles = [];
    const count = 48;
    for (let i = 0; i < count; i++) {
      this.particles.push({
        angle: Math.random() * Math.PI * 2,
        distance: 40 + Math.random() * 80,
        speed: 0.008 + Math.random() * 0.015,
        size: 1 + Math.random() * 2.5,
        alpha: 0.2 + Math.random() * 0.8,
        pulseSpeed: 1 + Math.random() * 3
      });
    }
  }

  handleResize() {
    if (!this.canvas) return;
    const rect = this.canvas.parentElement ? this.canvas.parentElement.getBoundingClientRect() : { width: 260, height: 260 };
    const dpr = Math.min(window.devicePixelRatio || 1, 2);

    const size = Math.min(rect.width || 260, 320);
    this.canvas.width = size * dpr;
    this.canvas.height = size * dpr;
    this.canvas.style.width = `${size}px`;
    this.canvas.style.height = `${size}px`;

    this.width = size;
    this.height = size;
    this.centerX = size / 2;
    this.centerY = size / 2;

    if (this.ctx) {
      this.ctx.setTransform(1, 0, 0, 1, 0, 0);
      this.ctx.scale(dpr, dpr);
    }
  }

  setState(newState) {
    if (!newState) return;
    const lower = newState.toLowerCase();
    const prev = this.state;

    if (lower.includes('listen')) {
      this.state = 'listening';
    } else if (lower.includes('think') || lower.includes('process')) {
      this.state = 'processing';
    } else if (lower.includes('speak')) {
      this.state = 'speaking';
    } else if (lower.includes('interrupt')) {
      this.state = 'interrupted';
    } else if (lower.includes('idle') || lower.includes('ready')) {
      this.state = 'idle';
    } else {
      this.state = 'idle';
    }

    if (prev === 'speaking' && this.state === 'listening') {
      this.triggerShockwave();
    }

    this.updateContainerClasses();
  }

  updateContainerClasses() {
    if (!this.orbContainer) return;
    this.orbContainer.classList.remove('state-idle', 'state-listening', 'state-processing', 'state-speaking', 'state-interrupted');
    this.orbContainer.classList.add(`state-${this.state}`);

    // Update outer halo glow
    const halo = document.getElementById('orb-outer-halo');
    if (halo) {
      const palette = this.palettes[this.state] || this.palettes.idle;
      halo.style.background = `radial-gradient(circle, ${palette.glow} 0%, transparent 70%)`;
    }
  }

  setVolume(rawVol) {
    // rawVol from cpal is typically 0.001 - 0.25
    this.targetVolume = Math.min(1.0, Math.max(0.0, rawVol * 4.5));
  }

  triggerShockwave() {
    this.shockwaves.push({
      radius: 30,
      maxRadius: 130,
      alpha: 1.0,
      width: 4
    });

    const shockEl = document.getElementById('orb-shockwave');
    if (shockEl) {
      shockEl.classList.remove('active');
      void shockEl.offsetWidth; // Force reflow
      shockEl.classList.add('active');
    }
  }

  start() {
    if (this.running) return;
    this.running = true;
    this.handleResize();
    this.animate();
  }

  stop() {
    this.running = false;
    if (this.animId) {
      cancelAnimationFrame(this.animId);
      this.animId = null;
    }
  }

  animate() {
    if (!this.running) return;
    this.time += 0.016;

    // Smooth volume interpolation
    this.smoothVolume += (this.targetVolume - this.smoothVolume) * 0.18;
    this.targetVolume *= 0.92; // Natural acoustic decay

    if (this.state === 'speaking') {
      // Simulate rich conversational harmonic envelope when speaking
      this.speakingRhythm = Math.sin(this.time * 6.5) * 0.35 + Math.sin(this.time * 11) * 0.25 + 0.4;
      this.smoothVolume = Math.max(this.smoothVolume, this.speakingRhythm * 0.65);
    }

    this.renderCanvas();
    this.updateSoundwaveBars();

    this.animId = requestAnimationFrame(() => this.animate());
  }

  renderCanvas() {
    if (!this.ctx || !this.width) return;
    const ctx = this.ctx;
    const palette = this.palettes[this.state] || this.palettes.idle;

    ctx.clearRect(0, 0, this.width, this.height);

    const energyBoost = this.smoothVolume * 35;
    const baseRadius = 38 + Math.sin(this.time * 2.2) * 3 + energyBoost;

    // 1. Draw Expanding Shockwaves
    for (let i = this.shockwaves.length - 1; i >= 0; i--) {
      const sw = this.shockwaves[i];
      sw.radius += 4.5;
      sw.alpha *= 0.92;
      sw.width = Math.max(1, sw.width * 0.95);

      ctx.save();
      ctx.beginPath();
      ctx.arc(this.centerX, this.centerY, sw.radius, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(255, 255, 255, ${sw.alpha * 0.8})`;
      ctx.lineWidth = sw.width;
      ctx.stroke();
      ctx.restore();

      if (sw.alpha < 0.02 || sw.radius >= sw.maxRadius) {
        this.shockwaves.splice(i, 1);
      }
    }

    // 2. Render Outer Nebular Chromatic Glow
    const glowGrad = ctx.createRadialGradient(
      this.centerX, this.centerY, baseRadius * 0.2,
      this.centerX, this.centerY, baseRadius * 2.2
    );
    glowGrad.addColorStop(0, palette.core1);
    glowGrad.addColorStop(0.4, palette.core2);
    glowGrad.addColorStop(0.8, palette.glow);
    glowGrad.addColorStop(1, 'transparent');

    ctx.save();
    ctx.beginPath();
    ctx.arc(this.centerX, this.centerY, baseRadius * 2.2, 0, Math.PI * 2);
    ctx.fillStyle = glowGrad;
    ctx.fill();
    ctx.restore();

    // 3. Render 3D Gyroscopic Orbital Energy Rings
    this.renderGyroscopicRings(ctx, baseRadius, palette);

    // 4. Render Chromatic Neural Orbiting Particles
    this.renderOrbitingParticles(ctx, baseRadius, palette);

    // 5. Render Core Quantum Orb
    const coreGrad = ctx.createRadialGradient(
      this.centerX - baseRadius * 0.25, this.centerY - baseRadius * 0.25, baseRadius * 0.05,
      this.centerX, this.centerY, baseRadius
    );
    coreGrad.addColorStop(0, '#ffffff');
    coreGrad.addColorStop(0.3, palette.core1);
    coreGrad.addColorStop(0.75, palette.core2);
    coreGrad.addColorStop(1, 'rgba(10, 10, 20, 0.8)');

    ctx.save();
    ctx.beginPath();
    ctx.arc(this.centerX, this.centerY, baseRadius, 0, Math.PI * 2);
    ctx.fillStyle = coreGrad;
    ctx.shadowColor = palette.ring;
    ctx.shadowBlur = 18 + this.smoothVolume * 24;
    ctx.fill();
    ctx.restore();

    // 6. Specular Highlight Glint
    ctx.save();
    ctx.beginPath();
    ctx.arc(this.centerX - baseRadius * 0.35, this.centerY - baseRadius * 0.35, baseRadius * 0.25, 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(255, 255, 255, 0.45)';
    ctx.fill();
    ctx.restore();
  }

  renderGyroscopicRings(ctx, baseRadius, palette) {
    const ringSpeed = this.state === 'processing' ? 0.06 : 0.02;
    this.ringAngle1 += ringSpeed;
    this.ringAngle2 -= ringSpeed * 0.75;
    this.ringAngle3 += ringSpeed * 1.2;

    const ringRadii = [baseRadius * 1.35, baseRadius * 1.65, baseRadius * 1.95];

    ctx.save();
    ctx.lineWidth = 1.6;

    // Ring 1 (Tilted X-Axis)
    ctx.beginPath();
    ctx.ellipse(
      this.centerX, this.centerY,
      ringRadii[0], ringRadii[0] * Math.abs(Math.sin(this.ringAngle1)),
      this.ringAngle1 * 0.3, 0, Math.PI * 2
    );
    ctx.strokeStyle = `rgba(${this.hexToRgb(palette.ring)}, 0.45)`;
    ctx.setLineDash([8, 6]);
    ctx.stroke();

    // Ring 2 (Tilted Y-Axis)
    ctx.beginPath();
    ctx.ellipse(
      this.centerX, this.centerY,
      ringRadii[1] * Math.abs(Math.cos(this.ringAngle2)), ringRadii[1],
      this.ringAngle2 * 0.5, 0, Math.PI * 2
    );
    ctx.strokeStyle = `rgba(${this.hexToRgb(palette.ring)}, 0.35)`;
    ctx.setLineDash([4, 8]);
    ctx.stroke();

    // Ring 3 (Z-Spin Outer Halo)
    ctx.beginPath();
    ctx.arc(this.centerX, this.centerY, ringRadii[2], 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(${this.hexToRgb(palette.ring)}, 0.2)`;
    ctx.setLineDash([12, 10]);
    ctx.stroke();

    ctx.restore();
  }

  renderOrbitingParticles(ctx, baseRadius, palette) {
    ctx.save();
    const speedMultiplier = this.state === 'processing' ? 3.5 : (this.state === 'speaking' ? 2.0 : 1.0);

    for (const p of this.particles) {
      p.angle += p.speed * speedMultiplier;
      const currentDist = p.distance + Math.sin(this.time * p.pulseSpeed) * 8 + this.smoothVolume * 25;
      const px = this.centerX + Math.cos(p.angle) * currentDist;
      const py = this.centerY + Math.sin(p.angle) * currentDist;

      ctx.beginPath();
      ctx.arc(px, py, p.size, 0, Math.PI * 2);
      ctx.fillStyle = palette.particles;
      ctx.globalAlpha = p.alpha * (0.4 + this.smoothVolume * 0.6);
      ctx.shadowColor = palette.ring;
      ctx.shadowBlur = 6;
      ctx.fill();
    }
    ctx.restore();
  }

  updateSoundwaveBars() {
    if (!this.barElements || this.barElements.length === 0) return;
    const vol = this.smoothVolume;
    const palette = this.palettes[this.state] || this.palettes.idle;

    for (let i = 0; i < this.barElements.length; i++) {
      const bar = this.barElements[i];
      // Symmetrical Gaussian curve centered around middle bars
      const centerDist = Math.abs(i - (this.barCount / 2)) / (this.barCount / 2);
      const gaussian = Math.exp(-centerDist * centerDist * 2.2);

      let height = 4;
      if (this.state === 'idle') {
        height = 4 + Math.sin(this.time * 3 + i * 0.4) * 3;
      } else if (this.state === 'listening') {
        height = 6 + (vol * 48 * gaussian) + Math.sin(this.time * 8 + i * 0.5) * 6;
      } else if (this.state === 'processing') {
        height = 8 + Math.sin(this.time * 12 + i * 0.8) * 16;
      } else if (this.state === 'speaking') {
        height = 8 + (vol * 56 * gaussian) + Math.sin(this.time * 14 + i * 0.6) * 14;
      }

      bar.style.height = `${Math.max(4, Math.min(60, height))}px`;
      bar.style.background = palette.bars;
    }
  }

  hexToRgb(hex) {
    if (!hex || !hex.startsWith('#')) return '99, 102, 241';
    const clean = hex.replace('#', '');
    const num = parseInt(clean, 16);
    return `${(num >> 16) & 255}, ${(num >> 8) & 255}, ${num & 255}`;
  }
}

// Global instance handle
let globalOrb = null;

export function getVoiceOrbInstance() {
  if (!globalOrb) {
    globalOrb = new VoiceOrbVisualizer();
  }
  return globalOrb;
}
