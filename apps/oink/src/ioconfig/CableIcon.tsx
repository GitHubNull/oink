import { Icon } from 'oink-ui';

/** Original cable glyph (design sandbox i-cable): an S-curve lead with a connector at each end. */
export function CableIcon() {
  return (
    <Icon aria-hidden>
      <path d="M4.8 15.2c5.2 0 5.2-10.4 10.4-10.4"/>
      <circle cx="4.8" cy="15.2" r="2.2"/>
      <circle cx="15.2" cy="4.8" r="2.2"/>
    </Icon>
  );
}
