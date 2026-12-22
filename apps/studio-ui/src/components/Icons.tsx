import React from 'react';
import { ShapeMode } from '../types';

export interface IconProps {
  className?: string;
}

const baseProps: React.SVGProps<SVGSVGElement> = {
  width: 16,
  height: 16,
  viewBox: '0 0 24 24',
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.5,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
  'aria-hidden': true,
};

export const MusicroboLogo: React.FC<IconProps> = ({ className }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 512 512"
    width={32}
    height={32}
    className={className}
    aria-hidden="true"
  >
    <rect width="512" height="512" rx="112" fill="#16161D" />
    <g stroke="#7C6CFF" strokeWidth="48" strokeLinecap="round">
      <path d="M112 136V376" />
      <path d="M184 192V264" />
      <path d="M256 248V320" />
      <path d="M328 192V264" />
      <path d="M400 136V376" />
    </g>
  </svg>
);

export const SlidersIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <line x1="4" y1="21" x2="4" y2="14" />
    <line x1="4" y1="10" x2="4" y2="3" />
    <line x1="12" y1="21" x2="12" y2="12" />
    <line x1="12" y1="8" x2="12" y2="3" />
    <line x1="20" y1="21" x2="20" y2="16" />
    <line x1="20" y1="12" x2="20" y2="3" />
    <line x1="2" y1="14" x2="6" y2="14" />
    <line x1="10" y1="8" x2="14" y2="8" />
    <line x1="18" y1="16" x2="22" y2="16" />
  </svg>
);

export const StarIcon: React.FC<IconProps & { filled?: boolean }> = ({ className, filled }) => (
  <svg
    {...baseProps}
    fill={filled ? 'currentColor' : 'none'}
    className={className}
  >
    <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
  </svg>
);

export const BezierIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <circle cx="5" cy="18" r="2.5" />
    <circle cx="19" cy="6" r="2.5" />
    <path d="M5 15.5C5 9.5 11.5 6 16.5 6" />
    <line x1="5" y1="6" x2="11" y2="6" />
    <circle cx="4" cy="6" r="1.5" />
  </svg>
);

export const CodeIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <polyline points="16 18 22 12 16 6" />
    <polyline points="8 6 2 12 8 18" />
    <line x1="13.5" y1="4" x2="10.5" y2="20" />
  </svg>
);

export const AudioLinesIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M2 10v4" />
    <path d="M6 6v12" />
    <path d="M10 3v18" />
    <path d="M14 8v8" />
    <path d="M18 5v14" />
    <path d="M22 10v4" />
  </svg>
);

export const MonitorIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <rect x="2" y="3" width="20" height="14" rx="2" />
    <line x1="8" y1="21" x2="16" y2="21" />
    <line x1="12" y1="17" x2="12" y2="21" />
  </svg>
);

export const RefreshIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
    <path d="M3 3v5h5" />
    <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
    <path d="M16 16h5v5" />
  </svg>
);

export const UploadIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="17 8 12 3 7 8" />
    <line x1="12" y1="3" x2="12" y2="15" />
  </svg>
);

export const BookOpenIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z" />
    <path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z" />
  </svg>
);

export const TrashIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <polyline points="3 6 5 6 21 6" />
    <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
    <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
  </svg>
);

export const PencilIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z" />
  </svg>
);

export const CheckIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <polyline points="20 6 9 17 4 12" />
  </svg>
);

export const XIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <line x1="18" y1="6" x2="6" y2="18" />
    <line x1="6" y1="6" x2="18" y2="18" />
  </svg>
);

export const PlusIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <line x1="12" y1="5" x2="12" y2="19" />
    <line x1="5" y1="12" x2="19" y2="12" />
  </svg>
);

export const LockIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <rect x="3" y="11" width="18" height="11" rx="2" />
    <path d="M7 11V7a5 5 0 0 1 10 0v4" />
  </svg>
);

export const LayersIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <polygon points="12 2 2 7 12 12 22 7 12 2" />
    <polyline points="2 12 12 17 22 12" />
    <polyline points="2 17 12 22 22 17" />
  </svg>
);

export const GaugeIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="m12 14 4-4" />
    <path d="M3.34 19a10 10 0 1 1 17.32 0" />
  </svg>
);

export const RotateCcwIcon: React.FC<IconProps> = ({ className }) => (
  <svg {...baseProps} className={className}>
    <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
    <path d="M3 3v5h5" />
  </svg>
);

export const ShapeGlyph: React.FC<{ mode: ShapeMode }> = ({ mode }) => {
  const props: React.SVGProps<SVGSVGElement> = {
    width: 20,
    height: 20,
    viewBox: '0 0 24 24',
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.5,
    strokeLinecap: 'round',
    strokeLinejoin: 'round',
    'aria-hidden': true,
  };

  switch (mode) {
    case 'radial_circle':
      return (
        <svg {...props}>
          <circle cx="12" cy="12" r="7" />
          <circle cx="12" cy="12" r="2.5" />
          <line x1="12" y1="2" x2="12" y2="5" />
          <line x1="12" y1="19" x2="12" y2="22" />
          <line x1="2" y1="12" x2="5" y2="12" />
          <line x1="19" y1="12" x2="22" y2="12" />
        </svg>
      );
    case 'linear_wave':
      return (
        <svg {...props}>
          <line x1="2" y1="12" x2="22" y2="12" strokeOpacity="0.45" />
          <line x1="4" y1="9" x2="4" y2="15" />
          <line x1="8" y1="6" x2="8" y2="18" />
          <line x1="12" y1="4" x2="12" y2="20" />
          <line x1="16" y1="7" x2="16" y2="17" />
          <line x1="20" y1="10" x2="20" y2="14" />
        </svg>
      );
    case 'star_polygon':
      return (
        <svg {...props}>
          <polygon points="12 3 14.8 8.8 21 9.6 16.4 14 17.6 20.2 12 17.2 6.4 20.2 7.6 14 3 9.6 9.2 8.8 12 3" />
        </svg>
      );
    case 'heart':
      return (
        <svg {...props}>
          <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
        </svg>
      );
    case 'hexagon':
      return (
        <svg {...props}>
          <polygon points="12 2.5 20.2 7.25 20.2 16.75 12 21.5 3.8 16.75 3.8 7.25 12 2.5" />
        </svg>
      );
    case 'custom_svg':
      return (
        <svg {...props}>
          <path d="M4 17C7 8 11 16 14 7c2 4 4 6 6 5" />
          <circle cx="4" cy="17" r="1.5" />
          <circle cx="14" cy="7" r="1.5" />
          <circle cx="20" cy="12" r="1.5" />
        </svg>
      );
  }
};

export const PresetSpecimen: React.FC<{ name: string }> = ({ name }) => {
  const common: React.SVGProps<SVGSVGElement> = {
    width: 40,
    height: 40,
    viewBox: '0 0 40 40',
    fill: 'none',
    'aria-hidden': true,
  };

  if (name === 'Minimal Wave') {
    return (
      <svg {...common}>
        <rect x="0.5" y="0.5" width="39" height="39" rx="7.5" fill="#111112" stroke="rgba(237,237,237,0.08)" />
        <line x1="7" y1="20" x2="33" y2="20" stroke="rgba(237,237,237,0.22)" strokeWidth="1" />
        <line x1="10" y1="16" x2="10" y2="24" stroke="#a1a1a6" strokeWidth="1.75" strokeLinecap="round" />
        <line x1="15" y1="12" x2="15" y2="28" stroke="#ededed" strokeWidth="1.75" strokeLinecap="round" />
        <line x1="20" y1="9" x2="20" y2="31" stroke="#ededed" strokeWidth="1.75" strokeLinecap="round" />
        <line x1="25" y1="13" x2="25" y2="27" stroke="#ededed" strokeWidth="1.75" strokeLinecap="round" />
        <line x1="30" y1="17" x2="30" y2="23" stroke="#a1a1a6" strokeWidth="1.75" strokeLinecap="round" />
      </svg>
    );
  }

  if (name === 'Cosmic Clarity') {
    return (
      <svg {...common}>
        <rect x="0.5" y="0.5" width="39" height="39" rx="7.5" fill="#111112" stroke="rgba(237,237,237,0.08)" />
        <circle cx="20" cy="20" r="8.5" stroke="#ededed" strokeWidth="1.5" />
        <circle cx="20" cy="20" r="3" stroke="#e5a03b" strokeWidth="1.5" />
        <line x1="20" y1="7" x2="20" y2="10" stroke="#e5a03b" strokeWidth="1.5" strokeLinecap="round" />
        <line x1="20" y1="30" x2="20" y2="33" stroke="#a1a1a6" strokeWidth="1.5" strokeLinecap="round" />
        <line x1="7" y1="20" x2="10" y2="20" stroke="#a1a1a6" strokeWidth="1.5" strokeLinecap="round" />
        <line x1="30" y1="20" x2="33" y2="20" stroke="#e5a03b" strokeWidth="1.5" strokeLinecap="round" />
        <line x1="10.8" y1="10.8" x2="13" y2="13" stroke="#a1a1a6" strokeWidth="1.5" strokeLinecap="round" />
        <line x1="29.2" y1="10.8" x2="27" y2="13" stroke="#ededed" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
    );
  }

  if (name === 'Clock Circle') {
    return (
      <svg {...common}>
        <rect x="0.5" y="0.5" width="39" height="39" rx="7.5" fill="#111112" stroke="rgba(237,237,237,0.08)" />
        <circle cx="20" cy="20" r="10.5" stroke="#38d6f5" strokeWidth="1.25" strokeDasharray="1.8 2.2" />
        <rect x="13" y="16.5" width="14" height="7" rx="2" stroke="#ededed" strokeWidth="1.2" />
      </svg>
    );
  }

  // Custom saved preset specimen
  return (
    <svg {...common}>
      <rect x="0.5" y="0.5" width="39" height="39" rx="7.5" fill="#111112" stroke="rgba(237,237,237,0.08)" />
      <rect x="11" y="11" width="18" height="18" rx="4" stroke="#a1a1a6" strokeWidth="1.4" />
      <circle cx="20" cy="20" r="4" stroke="#e5a03b" strokeWidth="1.5" />
    </svg>
  );
};
