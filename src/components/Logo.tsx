/** Logo « la boîte ouverte » (piste A). */
export function Logo({ size = 28, detailed = false }: { size?: number; detailed?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="0 0 120 120" aria-hidden="true">
      <rect width="120" height="120" rx="27" fill="#3346D3" />
      <path d="M38 24h34l12 12v46H38z" fill="#FFFFFF" />
      {detailed && (
        <>
          <path d="M72 24v12h12" fill="#C9D0F7" />
          <path
            d="M46 46h28M46 54h28M46 62h18"
            stroke="#3346D3"
            strokeWidth="3"
            strokeLinecap="round"
          />
          <path d="M22 64l16 -8h44l16 8z" fill="#E8A24A" />
          <path d="M22 64l-6 12h20l2 -12M98 64l6 12H84l-2 -12" fill="#D98E34" />
        </>
      )}
      <path d="M22 64h76v24a8 8 0 0 1 -8 8H30a8 8 0 0 1 -8 -8z" fill="#F2B866" />
    </svg>
  );
}
