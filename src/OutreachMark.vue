<template>
  <svg class="outreach-mark" viewBox="0 0 425 225" fill="none" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id="outreach-trace" x1="50" y1="190" x2="400" y2="20" gradientUnits="userSpaceOnUse">
        <stop stop-color="#554354"/><stop offset=".57" stop-color="#db729e"/><stop offset="1" stop-color="#d6b46b"/>
      </linearGradient>
      <pattern id="outreach-grid" width="28" height="28" patternUnits="userSpaceOnUse">
        <path d="M28 0H0V28" stroke="#b76996" stroke-opacity=".11"/>
      </pattern>
    </defs>
    <path d="M0 0H425V225H0Z" fill="url(#outreach-grid)"/>
    <g stroke="#80566e" stroke-opacity=".35">
      <circle class="route-globe" cx="292" cy="113" r="77"/>
      <ellipse cx="292" cy="113" rx="50" ry="77"/>
      <ellipse cx="292" cy="113" rx="23" ry="77"/>
      <path d="M215 113H369M227 72C259 92 325 92 357 72M227 154C259 134 325 134 357 154"/>
    </g>
    <path class="trace trace-main" d="M89 190c37-3 69-26 96-51 21-18 88-90 193-86" stroke="url(#outreach-trace)" stroke-width="2" stroke-dasharray="5 6"/>
    <path class="trace trace-branch" d="M186 139c37 29 97 37 166 19" stroke="#5d997f" stroke-opacity=".6" stroke-dasharray="3 6"/>
    <circle class="waypoint" cx="89" cy="190" r="4" fill="#e07ba8"/>
    <circle class="waypoint midway" cx="186" cy="139" r="5" fill="#ef88b5"/>
    <circle class="waypoint arrival" cx="378" cy="53" r="5" fill="#d5b66c"/>
    <circle class="waypoint branch" cx="352" cy="158" r="4" fill="#7fc9a6"/>
    <path class="route-plane" d="m264 84 40-14-23 35-5-15-12-6Zm12 6 28-20" stroke="#f6a5c5" stroke-width="1.7" stroke-linejoin="round"/>
  </svg>
</template>

<style scoped>
.outreach-mark { display: block; width: 170px; height: auto; aspect-ratio: 425 / 225; }
@media (max-width: 950px) { .outreach-mark { width: 142px; } }
@media (max-width: 650px) { .outreach-mark { width: 108px; } }
@media (prefers-reduced-motion: no-preference) {
  .trace-main { animation: primary-route 11s linear infinite; }
  .trace-branch { animation: secondary-route 12s linear infinite; }
  .waypoint { animation: relay 7s ease-in-out infinite; }
  .midway { animation-delay: -5.7s; }
  .arrival { animation-delay: -4.1s; }
  .branch { animation-delay: -2.9s; }
  .route-plane {
    transform-box: fill-box; transform-origin: center;
    animation: glide 17s ease-in-out infinite alternate;
  }
}
@keyframes primary-route { to { stroke-dashoffset: -33; } }
@keyframes secondary-route { to { stroke-dashoffset: -27; } }
@keyframes relay { 0%, 100% { opacity: .65; } 48% { opacity: 1; } }
@keyframes glide {
  from { transform: translate(-8px, 6px) rotate(-3deg); }
  55% { transform: translate(8px, -3px) rotate(1deg); }
  to { transform: translate(20px, -15px) rotate(-3deg); }
}
</style>
