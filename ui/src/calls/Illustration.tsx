// Ilustração própria da tela inicial de Ligações: notebook com uma ligação na tela e um balão verde
// com telefone saindo dele. Flat, só com as cores do tema (funciona no escuro e no claro).
export function CallsIllustration({ width = 248 }: { width?: number }) {
  const h = Math.round((width * 168) / 248);
  return (
    <svg width={width} height={h} viewBox="0 0 248 168" fill="none" aria-hidden focusable="false">
      {/* Fundo */}
      <ellipse cx="124" cy="92" rx="112" ry="66" fill="var(--accent)" opacity="0.07" />
      <circle cx="34" cy="44" r="5" fill="var(--accent)" opacity="0.25" />
      <circle cx="220" cy="128" r="4" fill="var(--accent)" opacity="0.3" />
      <circle cx="20" cy="112" r="3" fill="var(--text-muted)" opacity="0.35" />

      {/* Tela do notebook */}
      <rect x="54" y="38" width="132" height="86" rx="9" fill="var(--surface-hover)" stroke="color-mix(in srgb, var(--text) 10%, transparent)" />
      <rect x="61" y="45" width="118" height="70" rx="5" fill="var(--panel)" />
      {/* Ligação em andamento na tela */}
      <circle cx="120" cy="70" r="13" fill="var(--accent)" opacity="0.22" />
      <circle cx="120" cy="66.5" r="4.6" fill="var(--accent)" />
      <path d="M111.5 78.5a8.5 6 0 0 1 17 0" fill="var(--accent)" />
      <rect x="102" y="90" width="36" height="4" rx="2" fill="var(--text-muted)" opacity="0.55" />
      <rect x="109" y="97.5" width="22" height="3" rx="1.5" fill="var(--text-muted)" opacity="0.3" />
      <circle cx="108" cy="108" r="3.4" fill="var(--text-muted)" opacity="0.35" />
      <circle cx="132" cy="108" r="3.4" fill="var(--danger)" opacity="0.85" />
      {/* Base */}
      <path d="M38 126h172l-9 11a5 5 0 0 1-3.9 1.9H50.9A5 5 0 0 1 47 137Z" fill="var(--surface)" stroke="color-mix(in srgb, var(--text) 10%, transparent)" />
      <path d="M38 126h172" stroke="var(--divider)" strokeWidth="1.5" />
      <rect x="106" y="126" width="36" height="4" rx="2" fill="var(--surface-hover)" />

      {/* Balão com telefone */}
      <path d="M186 16c14.4 0 26 10.8 26 24.2 0 13.3-11.6 24.1-26 24.1-3.3 0-6.5-.6-9.4-1.6l-10.1 4.5 2.7-9.6c-5.6-4.4-9.2-10.6-9.2-17.4C160 26.8 171.6 16 186 16Z" fill="var(--accent)" />
      <g transform="translate(175.5 29.5) scale(0.88)" stroke="#fff" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
        <path d="M13.832 16.568a1 1 0 0 0 1.213-.303l.355-.465A2 2 0 0 1 17 15h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2A18 18 0 0 1 2 4a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-.8 1.6l-.468.351a1 1 0 0 0-.292 1.233 14 14 0 0 0 6.392 6.384" />
      </g>
      {/* Ondas de som */}
      <path d="M219 30a14 14 0 0 1 0 20" stroke="var(--accent)" strokeWidth="2.4" strokeLinecap="round" opacity="0.55" />
      <path d="M225.5 24a23 23 0 0 1 0 32" stroke="var(--accent)" strokeWidth="2.4" strokeLinecap="round" opacity="0.3" />
    </svg>
  );
}
