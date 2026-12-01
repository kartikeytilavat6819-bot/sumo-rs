import type { SVGProps } from 'react';

export type IconName =
  | 'road'
  | 'layers'
  | 'bus'
  | 'bike'
  | 'shield'
  | 'play'
  | 'pause'
  | 'reset'
  | 'cube'
  | 'top'
  | 'arrow'
  | 'check'
  | 'info'
  | 'external';

const PATHS: Record<IconName, string> = {
  road: 'M8 3 5 21M16 3l3 18M12 4v3m0 4v4m0 4v3',
  layers: 'm12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5',
  bus: 'M5 6a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v12H5V6Zm0 5h14M8 18v2m8-2v2M8 9h8',
  bike: 'M5 19a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm14 0a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM5 15l4-7 4 7h6m-6-7 4-2',
  shield: 'M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6l-8-3Zm-4 9 3 3 5-6',
  play: 'm8 5 11 7-11 7V5Z',
  pause: 'M8 5v14M16 5v14',
  reset: 'M4 10a8 8 0 1 1 2 8M4 4v6h6',
  cube: 'm12 3 9 5v9l-9 5-9-5V8l9-5Zm0 10 9-5M12 13 3 8m9 5v9',
  top: 'M4 4h16v16H4V4Zm0 6h16M10 4v16',
  arrow: 'M5 12h14m-5-5 5 5-5 5',
  check: 'm5 12 4 4L19 6',
  info: 'M12 10v7m0-11v.01M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z',
  external: 'M14 4h6v6m0-6-9 9M10 4H5a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-5',
};

interface IconProps extends SVGProps<SVGSVGElement> {
  name: IconName;
  size?: number;
}

export function Icon({ name, size = 18, ...props }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...props}
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
