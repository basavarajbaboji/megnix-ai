// Neural Particle Animation System
// Ultra-premium futuristic cyber neural visualization

class NeuralParticleSystem {
    constructor(canvasId) {
        this.canvas = document.getElementById(canvasId);
        if (!this.canvas) return;

        this.ctx = this.canvas.getContext('2d');
        this.particles = [];
        this.energyRings = [];
        this.dataArcs = [];
        this.state = 'idle'; // idle, listening, thinking, speaking
        this.animationId = null;
        this.time = 0;
        this.pulsePhase = 0;
        this.vortexAngle = 0;
        this.speechIntensity = 0;
        this.targetIntensity = 0;
        this.facePoints = [];
        this.shatterParticles = [];

        // Multicolor spectrum - dynamic color mixing
        this.colorHues = [195, 260, 290, 320, 180, 240]; // Cyan, Purple, Pink, Magenta, Teal, Blue

        this.init();
    }

    init() {
        this.resize();
        window.addEventListener('resize', () => this.resize());
        this.generateFacePoints();
        // Pause animation when tab/canvas is not visible to save CPU
        document.addEventListener('visibilitychange', () => {
            if (document.hidden) {
                this.stop();
            } else if (this.canvas && this.canvas.offsetParent !== null) {
                this.start();
            }
        });
        this.start();
    }

    resize() {
        const container = this.canvas.parentElement;
        const dpr = window.devicePixelRatio || 1;
        const rect = container.getBoundingClientRect();

        this.canvas.width = rect.width * dpr;
        this.canvas.height = rect.height * dpr;
        this.canvas.style.width = rect.width + 'px';
        this.canvas.style.height = rect.height + 'px';
        this.ctx.scale(dpr, dpr);

        this.width = rect.width;
        this.height = rect.height;
        this.centerX = this.width / 2;
        this.centerY = this.height / 2;

        this.initParticles();
    }

    initParticles() {
        this.particles = [];
        const count = Math.min(500, Math.floor(this.width * this.height / 2400));

        for (let i = 0; i < count; i++) {
            this.particles.push(this.createParticle());
        }
    }

    createParticle() {
        const angle = Math.random() * Math.PI * 2;
        const distance = 50 + Math.random() * 150;
        // Random multicolor hue
        const hue = this.colorHues[Math.floor(Math.random() * this.colorHues.length)];
        return {
            x: this.centerX + Math.cos(angle) * distance,
            y: this.centerY + Math.sin(angle) * distance,
            vx: (Math.random() - 0.5) * 0.5,
            vy: (Math.random() - 0.5) * 0.5,
            size: 0.5 + Math.random() * 2,
            alpha: 0.3 + Math.random() * 0.7,
            baseAlpha: 0.3 + Math.random() * 0.7,
            angle: angle,
            distance: distance,
            speed: 0.002 + Math.random() * 0.008,
            phase: Math.random() * Math.PI * 2,
            hue: hue,
            hueSpeed: (Math.random() - 0.5) * 2 // Color shift speed
        };
    }

    generateFacePoints() {
        // Abstract neural face silhouette points
        this.facePoints = [];
        const scale = 60;

        // Head outline - simplified geometric
        for (let i = 0; i < 50; i++) {
            const t = (i / 50) * Math.PI * 2;
            const r = scale * (1 + 0.2 * Math.sin(t * 2) + 0.1 * Math.cos(t * 3));
            this.facePoints.push({
                x: Math.cos(t) * r * 0.8,
                y: Math.sin(t) * r - 10,
                type: 'outline'
            });
        }

        // Eye positions - abstract geometric shapes
        [-1, 1].forEach(side => {
            for (let i = 0; i < 8; i++) {
                const t = (i / 8) * Math.PI * 2;
                this.facePoints.push({
                    x: side * 25 + Math.cos(t) * 12,
                    y: -15 + Math.sin(t) * 6,
                    type: 'eye'
                });
            }
        });

        // Neural connections
        for (let i = 0; i < 20; i++) {
            this.facePoints.push({
                x: (Math.random() - 0.5) * 80,
                y: (Math.random() - 0.5) * 100,
                type: 'neural'
            });
        }
    }

    setState(newState) {
        if (this.state === newState) return;

        const prevState = this.state;
        this.state = newState;

        // Shatter effect on interruption
        if (prevState === 'speaking' && newState === 'listening') {
            this.createShatterEffect();
        }

        // Adjust target intensity
        switch (newState) {
            case 'listening':
                this.targetIntensity = 0.4;
                break;
            case 'thinking':
                this.targetIntensity = 0.7;
                break;
            case 'speaking':
                this.targetIntensity = 1.0;
                break;
            default:
                this.targetIntensity = 0.2;
        }
    }

    createShatterEffect() {
        this.shatterParticles = [];
        for (let i = 0; i < 100; i++) {
            const angle = Math.random() * Math.PI * 2;
            const speed = 5 + Math.random() * 15;
            const hue = this.colorHues[Math.floor(Math.random() * this.colorHues.length)];
            this.shatterParticles.push({
                x: this.centerX,
                y: this.centerY,
                vx: Math.cos(angle) * speed,
                vy: Math.sin(angle) * speed,
                size: 2 + Math.random() * 4,
                alpha: 1,
                hue: hue
            });
        }
    }

    update() {
        this.time += 0.016;
        this.pulsePhase += 0.03;
        this.vortexAngle += 0.01;

        // Smooth intensity transition
        this.speechIntensity += (this.targetIntensity - this.speechIntensity) * 0.1;

        // Update particles based on state
        this.particles.forEach(p => {
            switch (this.state) {
                case 'idle':
                    this.updateParticleIdle(p);
                    break;
                case 'listening':
                    this.updateParticleListening(p);
                    break;
                case 'thinking':
                    this.updateParticleThinking(p);
                    break;
                case 'speaking':
                    this.updateParticleSpeaking(p);
                    break;
            }
        });

        // Update shatter particles
        this.shatterParticles.forEach(p => {
            p.x += p.vx;
            p.y += p.vy;
            p.vx *= 0.95;
            p.vy *= 0.95;
            p.alpha *= 0.95;
        });
        this.shatterParticles = this.shatterParticles.filter(p => p.alpha > 0.01);

        // Shift particle colors over time
        this.particles.forEach(p => {
            p.hue = (p.hue + p.hueSpeed * 0.5) % 360;
            if (p.hue < 0) p.hue += 360;
        });
    }

    updateParticleIdle(p) {
        // Gentle heartbeat pulse at center
        const pulse = Math.sin(this.pulsePhase * 2) * 0.5 + 0.5;
        const targetDist = 30 + pulse * 20;
        const dx = this.centerX - p.x;
        const dy = this.centerY - p.y;
        const dist = Math.sqrt(dx * dx + dy * dy);

        if (dist > 5) {
            p.x += dx * 0.01;
            p.y += dy * 0.01;
        }
        p.alpha = p.baseAlpha * 0.3 * (1 + pulse * 0.5);
    }

    updateParticleListening(p) {
        // Swirling inward vortex
        p.angle += p.speed;
        const targetDist = 40 + Math.sin(this.time + p.phase) * 30;
        p.distance += (targetDist - p.distance) * 0.02;

        const targetX = this.centerX + Math.cos(p.angle + this.vortexAngle) * p.distance;
        const targetY = this.centerY + Math.sin(p.angle + this.vortexAngle) * p.distance;

        p.x += (targetX - p.x) * 0.05;
        p.y += (targetY - p.y) * 0.05;
        p.alpha = p.baseAlpha * (0.5 + Math.sin(this.time * 3 + p.phase) * 0.3);
    }

    updateParticleThinking(p) {
        // Fast spinning neural processing
        p.angle += p.speed * 3;
        const wave = Math.sin(this.time * 5 + p.phase) * 0.5 + 0.5;
        const targetDist = 30 + wave * 60;
        p.distance += (targetDist - p.distance) * 0.1;

        const targetX = this.centerX + Math.cos(p.angle + this.vortexAngle * 2) * p.distance;
        const targetY = this.centerY + Math.sin(p.angle + this.vortexAngle * 2) * p.distance;

        p.x += (targetX - p.x) * 0.1;
        p.y += (targetY - p.y) * 0.1;
        p.alpha = p.baseAlpha * (0.7 + wave * 0.3);
    }

    updateParticleSpeaking(p) {
        // Form abstract holographic face shape
        const facePoint = this.facePoints[Math.floor(p.phase / (Math.PI * 2 / this.facePoints.length)) % this.facePoints.length];

        const wave = Math.sin(this.time * 8 + p.phase);
        const targetX = this.centerX + facePoint.x + wave * 5;
        const targetY = this.centerY + facePoint.y + wave * 3;

        p.x += (targetX - p.x) * 0.03;
        p.y += (targetY - p.y) * 0.03;

        // Flowing wave effect
        p.x += Math.sin(this.time * 4 + p.y * 0.05) * 1;
        p.alpha = p.baseAlpha * (0.6 + Math.sin(this.time * 6 + p.phase) * 0.4);
    }

    render() {
        this.ctx.clearRect(0, 0, this.width, this.height);

        // Background glow
        this.renderBackgroundGlow();

        // Core pulse
        this.renderCorePulse();

        // Energy rings
        this.renderEnergyRings();

        // Particles
        this.renderParticles();

        // Data arcs
        this.renderDataArcs();

        // Shatter effect
        this.renderShatterParticles();
    }

    renderBackgroundGlow() {
        const radius = Math.max(this.width, this.height) * 0.6;
        const gradient = this.ctx.createRadialGradient(
            this.centerX, this.centerY, 0,
            this.centerX, this.centerY, radius
        );

        const intensity = this.speechIntensity;
        // Dark shadow/void effect instead of colored glow
        gradient.addColorStop(0, `rgba(0, 0, 0, ${0.8 * intensity})`);
        gradient.addColorStop(0.5, `rgba(5, 5, 20, ${0.5 * intensity})`);
        gradient.addColorStop(1, 'transparent');

        this.ctx.fillStyle = gradient;
        this.ctx.fillRect(0, 0, this.width, this.height);
    }

    renderCorePulse() {
        const pulse = Math.sin(this.pulsePhase * 2) * 0.3 + 0.7;
        const coreSize = 15 + pulse * 10 * this.speechIntensity;

        // Outer glow
        const gradient = this.ctx.createRadialGradient(
            this.centerX, this.centerY, 0,
            this.centerX, this.centerY, coreSize * 3
        );
        gradient.addColorStop(0, `rgba(255, 255, 255, ${0.9 * this.speechIntensity})`);
        gradient.addColorStop(0.3, `rgba(0, 212, 255, ${0.5 * this.speechIntensity})`);
        gradient.addColorStop(0.6, `rgba(168, 85, 247, ${0.3 * this.speechIntensity})`);
        gradient.addColorStop(1, 'transparent');

        this.ctx.beginPath();
        this.ctx.arc(this.centerX, this.centerY, coreSize * 3, 0, Math.PI * 2);
        this.ctx.fillStyle = gradient;
        this.ctx.fill();

        // Core
        this.ctx.beginPath();
        this.ctx.arc(this.centerX, this.centerY, coreSize, 0, Math.PI * 2);
        this.ctx.fillStyle = `rgba(255, 255, 255, ${0.8 + pulse * 0.2})`;
        this.ctx.fill();
    }

    renderEnergyRings() {
        const ringCount = 3;

        for (let i = 0; i < ringCount; i++) {
            const phase = this.pulsePhase + i * Math.PI * 2 / ringCount;
            const expand = (Math.sin(phase) + 1) / 2;
            const radius = 30 + expand * 100 + i * 30;
            const alpha = (1 - expand) * 0.5 * this.speechIntensity;

            this.ctx.beginPath();
            this.ctx.arc(this.centerX, this.centerY, radius, 0, Math.PI * 2);
            this.ctx.strokeStyle = `rgba(0, 212, 255, ${alpha})`;
            this.ctx.lineWidth = 2 - expand;
            this.ctx.stroke();
        }
    }

    renderParticles() {
        this.particles.forEach(p => {
            const color = `hsl(${p.hue}, 80%, 60%)`;

            // Particle glow
            const gradient = this.ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.size * 3);
            gradient.addColorStop(0, `hsla(${p.hue}, 90%, 70%, ${p.alpha})`);
            gradient.addColorStop(1, 'transparent');

            this.ctx.beginPath();
            this.ctx.arc(p.x, p.y, p.size * 3, 0, Math.PI * 2);
            this.ctx.fillStyle = gradient;
            this.ctx.fill();

            // Particle core
            this.ctx.beginPath();
            this.ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            this.ctx.fillStyle = `rgba(255, 255, 255, ${p.alpha * 0.8})`;
            this.ctx.fill();
        });
    }

    renderDataArcs() {
        if (this.state !== 'speaking' && this.state !== 'thinking') return;

        const arcCount = 5;
        for (let i = 0; i < arcCount; i++) {
            const startAngle = this.time * (1 + i * 0.2) + i * Math.PI * 2 / arcCount;
            const arcLength = Math.PI * 0.3 + Math.sin(this.time * 3 + i) * 0.2;
            const radius = 80 + i * 15 + Math.sin(this.time * 2 + i) * 10;

            this.ctx.beginPath();
            this.ctx.arc(this.centerX, this.centerY, radius, startAngle, startAngle + arcLength);
            this.ctx.strokeStyle = `rgba(168, 85, 247, ${0.5 * this.speechIntensity})`;
            this.ctx.lineWidth = 2;
            this.ctx.lineCap = 'round';
            this.ctx.stroke();
        }
    }

    renderShatterParticles() {
        this.shatterParticles.forEach(p => {
            this.ctx.beginPath();
            this.ctx.arc(p.x, p.y, p.size, 0, Math.PI * 2);
            this.ctx.fillStyle = `hsla(${p.hue}, 90%, 60%, ${p.alpha})`;
            this.ctx.fill();
        });
    }

    animate() {
        this.update();
        this.render();
        this.animationId = requestAnimationFrame(() => this.animate());
    }

    start() {
        if (!this.animationId) {
            this.animate();
        }
    }

    stop() {
        if (this.animationId) {
            cancelAnimationFrame(this.animationId);
            this.animationId = null;
        }
    }
}

// Global instance
let neuralParticles = null;

// Initialize when DOM is ready
function initNeuralParticles() {
    const canvas = document.getElementById('neural-canvas');
    if (canvas && !neuralParticles) {
        neuralParticles = new NeuralParticleSystem('neural-canvas');
    }
}

// Set state from live mode
function setNeuralState(state) {
    if (neuralParticles) {
        neuralParticles.setState(state);
    }
}

// Export for use
window.NeuralParticleSystem = NeuralParticleSystem;
window.initNeuralParticles = initNeuralParticles;
window.setNeuralState = setNeuralState;

// Power-saving: Pause animations when window is unfocused or minimized
window.addEventListener('blur', () => {
    if (neuralParticles) {
        neuralParticles.stop();
    }
});

window.addEventListener('focus', () => {
    if (neuralParticles) {
        neuralParticles.start();
    }
});
