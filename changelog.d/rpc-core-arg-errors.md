Fixed

- **`getnetworkhashps`, `getdeploymentinfo`, and `getblocktemplate` refuse
  the arguments Core v32.1 refuses.** `getnetworkhashps` with `nblocks` 0 or
  below -1 is `-8` `Invalid nblocks. Must be a positive number or -1.`, and
  a `height` below -1 or past the tip is `-8` `Block does not exist at
  specified height`. Before, 0 meant the blocks since the last difficulty
  change, which is `-1` in Core, and a height past the tip meant the tip. A
  number that is not an `int` is `-1` `JSON integer out of range`; before, an
  integer past 32 bits was answered as if it fit. Another JSON type is `-3`
  `Wrong type passed`, as is a `getdeploymentinfo` `blockhash` that is not a
  string or a `getblocktemplate` `template_request` that is not an object;
  before, those two were ignored. `getblocktemplate` now checks its argument
  before it refuses a `-blocksonly` or downloading pool. Counting back to the
  last difficulty change no longer panics on a signet whose block time is
  longer than two weeks.
