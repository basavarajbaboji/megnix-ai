/**
 * Location & Device Context Module
 * Handles IP-based geolocation, timezone detection, and temporal context for AI prompts.
 * Extracted from main.js into a modular component.
 */

let userLocation = null;

const showToast = (msg, type) => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  }
};

export function loadLocationSettings() {
  const savedLocation = localStorage.getItem('userLocation');
  const locationEnabled = localStorage.getItem('locationEnabled') === 'true';

  const locationNameEl = document.getElementById('location-name');
  const locationDetailEl = document.getElementById('location-detail');
  const locationEnabledEl = document.getElementById('location-enabled');

  if (savedLocation) {
    try {
      userLocation = JSON.parse(savedLocation);
      if (locationNameEl) locationNameEl.textContent = userLocation.city || 'Unknown';
      if (locationDetailEl) locationDetailEl.textContent = `${userLocation.region}, ${userLocation.country}`;
    } catch (e) {
      console.warn('[Location] Failed to parse saved location');
    }
  }

  if (locationEnabledEl) {
    locationEnabledEl.checked = locationEnabled;
  }
}

export async function detectLocation() {
  const locationNameEl = document.getElementById('location-name');
  const locationDetailEl = document.getElementById('location-detail');

  if (locationNameEl) locationNameEl.textContent = 'Detecting...';
  if (locationDetailEl) locationDetailEl.textContent = 'Please wait...';

  try {
    const response = await fetch('https://ipapi.co/json/');
    const data = await response.json();

    if (data.city) {
      userLocation = {
        city: data.city,
        region: data.region,
        country: data.country_name,
        countryCode: data.country_code,
        lat: data.latitude,
        lon: data.longitude,
        timezone: data.timezone,
        ip: data.ip
      };

      localStorage.setItem('userLocation', JSON.stringify(userLocation));
      localStorage.setItem('locationEnabled', 'true');

      if (locationNameEl) locationNameEl.textContent = userLocation.city;
      if (locationDetailEl) locationDetailEl.textContent = `${userLocation.region}, ${userLocation.country}`;

      const locationEnabledEl = document.getElementById('location-enabled');
      if (locationEnabledEl) locationEnabledEl.checked = true;

      showToast(`📍 Location detected: ${userLocation.city}`);
      console.log('[Location] Detected:', userLocation);
    } else {
      throw new Error(data.error || 'Failed to detect location');
    }
  } catch (e) {
    console.error('[Location] Detection failed:', e);
    if (locationNameEl) locationNameEl.textContent = 'Detection failed';
    if (locationDetailEl) locationDetailEl.textContent = 'Check internet connection';
    showToast('Failed to detect location');
  }
}

export function getLocationContext() {
  if (!userLocation || localStorage.getItem('locationEnabled') !== 'true') {
    return null;
  }
  return `User's location: ${userLocation.city}, ${userLocation.region}, ${userLocation.country} (Timezone: ${userLocation.timezone})`;
}

export function getDateTimeContext() {
  const now = new Date();
  const options = {
    weekday: 'long',
    year: 'numeric',
    month: 'long',
    day: 'numeric'
  };
  const dateStr = now.toLocaleDateString('en-US', options);
  const timeStr = now.toLocaleTimeString('en-US', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: true
  });

  const hour = now.getHours();
  let timeOfDay;
  if (hour < 6) timeOfDay = 'early morning';
  else if (hour < 12) timeOfDay = 'morning';
  else if (hour < 17) timeOfDay = 'afternoon';
  else if (hour < 21) timeOfDay = 'evening';
  else timeOfDay = 'night';

  return `Current date and time: ${dateStr}, ${timeStr} (${timeOfDay})`;
}

export function getFullContext() {
  return null;
}

export function initLocationDetection() {
  const locationUpdateBtn = document.getElementById('location-update-btn');
  if (locationUpdateBtn) {
    locationUpdateBtn.onclick = detectLocation;
  }

  const locationEnabledToggle = document.getElementById('location-enabled');
  if (locationEnabledToggle) {
    locationEnabledToggle.onchange = (e) => {
      localStorage.setItem('locationEnabled', e.target.checked ? 'true' : 'false');
      if (e.target.checked && !userLocation) {
        detectLocation();
      }
    };
  }

  loadLocationSettings();

  // Attach to window for backwards-compatibility
  window.getLocationContext = getLocationContext;
  window.getDateTimeContext = getDateTimeContext;
  window.getFullContext = getFullContext;
  window.detectLocation = detectLocation;
}
