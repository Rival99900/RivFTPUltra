/** The mark: a bank, a river that draws the R, and the lantern that shows what is hidden. */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 128 128" aria-hidden="true">
      <defs>
        <linearGradient id="river" x1=".1" y1="0" x2=".9" y2="1">
          <stop offset="0" stopColor="#8FEAEA" />
          <stop offset=".55" stopColor="#35BCCB" />
          <stop offset="1" stopColor="#0F86A3" />
        </linearGradient>
        <clipPath id="tile">
          <rect width="128" height="128" rx="30" />
        </clipPath>
      </defs>
      <rect width="128" height="128" rx="30" fill="#0B2E3A" />
      <g clipPath="url(#tile)">
        <rect x="26" y="24" width="17" height="80" rx="3" fill="#F2F7F7" />
        <path
          d="M50 27a3 3 0 0 1 3-3h17c18.500 0 31 11 31 27 0 13.500-8.500 23.500-22 26.300C85 89 100 96 128 96v17C88 113 62 98 56.500 72V65.500a3 3 0 0 1 3-3H69c9 0 14.500-4 14.500-11.300S78 40 69 40H53a3 3 0 0 1-3-3z"
          fill="url(#river)"
        />
        <circle cx="62.500" cy="51.300" r="6" fill="#FFB938" />
      </g>
    </svg>
  );
}
