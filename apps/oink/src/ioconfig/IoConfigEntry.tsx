import { forwardRef } from 'react';
import { Button } from 'oink-ui';
import { tr } from '../i18n';
import { CableIcon } from './CableIcon';

/** Center-top pill on the arrangement canvas that opens the wiring cover. */
export const IoConfigEntry = forwardRef<HTMLButtonElement, { onOpen: () => void }>(function IoConfigEntry({ onOpen }, ref) {
  return (
    <Button ref={ref} variant="soft" size="sm" className="ioc-entry" aria-haspopup="dialog" onClick={onOpen}
      leading={<CableIcon/>}>
      {tr('接口连线')}
    </Button>
  );
});
