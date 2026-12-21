# Ethereum venue swaps

`map_mainnet_events` emits one row per accepted execution at its original log
index. Goliath records the event sender as the user. Other Ethereum venues
record the transaction origin. The independent
`store_mainnet_venue_pools` now starts at **9,562,480**, the first eligible
Balancer V1 factory block. Rebuild this store from that height for historical
coverage, including pools created before the previous start of 16,950,686.
Keep the hosted foundational store separate.

See [venue swaps](../venue-swaps/README.md) for Aero Slipstream and
PancakeSwap V3, the native projection and how to deduplicate against legacy
swaps by chain, block hash and log index. Exclude DODO route totals from pool
volume even when they carry a different log index.

## Additional Ethereum deployments

The [receipt tests](../venue-swaps/tests/ethereum.rs) replay a public
[registration and trade](../venue-swaps/tests/fixtures/ethereum.json) for each
deployment. Links show block and log index. The start gates both creation
and trade. These captures verify examples, without asserting full coverage.

| ID | Venue | Start | Factory or vault | Registration | Trade |
| ---: | --- | ---: | --- | --- | --- |
| 22 | Supernova Algebra | 24,390,427 | [`0x44b7fbd4d87149efa5347c451e74b9fd18e89c55`](https://etherscan.io/address/0x44b7fbd4d87149efa5347c451e74b9fd18e89c55#code) | [24,468,937 / 131](https://etherscan.io/tx/0x6bf95079eb3c0a95a6f4e16877819cfd85ffdd1551ecfebd3966051686a6fc41#eventlog) | [26,660,683 / 1245](https://etherscan.io/tx/0x1bf5db90888cc239329bbe7c69ea38c90a4f992b40b5ebab0f83a0b62a4d357a#eventlog) |
| 23 | Metric | 25,984,373 | [`0x2a53833cc95548cf52c7b159110e22d3a9018f32`](https://etherscan.io/address/0x2a53833cc95548cf52c7b159110e22d3a9018f32#code) | [26,194,875 / 889](https://etherscan.io/tx/0xdc80898519bf24e675b5565c2ead497aaaef4d5d7a4fe1b90fb4f4bb21ef7a39#eventlog) | [26,660,693 / 51](https://etherscan.io/tx/0xe26fb4ad61808f94b19e7c551cd47805ec964dc714218012835319a6b9cff1c4#eventlog) |
| 24 | Curve TriCrypto NG | 17,371,439 | [`0x0c0e5f2ff0ff18a3be9b835635039256dc4b4963`](https://etherscan.io/address/0x0c0e5f2ff0ff18a3be9b835635039256dc4b4963#code) | [17,770,413 / 212](https://etherscan.io/tx/0x836da6f7e1c02e3de1031dc5f6f9bb0a25586eb6614c2778ac33b92e35d0fd90#eventlog) | [26,660,684 / 1398](https://etherscan.io/tx/0x9503c37268e10ef0f1d916ffe0cc50929765accd3c10a7a0df5f9e2c0d627bcf#eventlog) |
| 24 | Curve TwoCrypto NG | 18,867,338 | [`0x98ee851a00abee0d95d08cf4ca2bdce32aeaaf7f`](https://etherscan.io/address/0x98ee851a00abee0d95d08cf4ca2bdce32aeaaf7f#code) | [26,484,876 / 1887](https://etherscan.io/tx/0x161515600ffbfd883d11c0ebc4c2baea514d0669260abafd6459437944981b96#eventlog) | [26,660,691 / 455](https://etherscan.io/tx/0x46efbbd3d064eb1a888e1fd17aa884e0d450aa5cc437476af4751b18bd9caec9#eventlog) |
| 25 | Balancer V1 | 9,562,480 | [`0x9424b1412450d0f8fc2255faf6046b98213b76bd`](https://etherscan.io/address/0x9424b1412450d0f8fc2255faf6046b98213b76bd#code) | [11,732,298 / 70](https://etherscan.io/tx/0x63cf6de2f14f80bdd173e12570732961d0a50a155086ca849f27b025d7a1a8a5#eventlog) | [26,660,690 / 1275](https://etherscan.io/tx/0xfae65d303010df5e30b20af0798c5eb9251d9d1c7e300f49f139911dc2757e2c#eventlog) |
| 26 | Balancer V2 Vault | 12,272,146 | [`0xba12222222228d8ba445958a75a0704d566bf2c8`](https://etherscan.io/address/0xba12222222228d8ba445958a75a0704d566bf2c8#code) | [17,663,805 / 354](https://etherscan.io/tx/0xa454b50418ac6508a1528f0292cf4f841f10947490846eb6fbcf5a31c15c2b03#eventlog) | [26,660,707 / 159](https://etherscan.io/tx/0x8e473f49db111fe9e025260903730f6f49057d43761cf5e6cfcf3daa18095859#eventlog) |
| 27 | Fluid T1 | 21,015,648 | [`0x91716c4eda1fb55e84bf8b4c7085f84285c19085`](https://etherscan.io/address/0x91716c4eda1fb55e84bf8b4c7085f84285c19085#code) | [21,354,360 / 197](https://etherscan.io/tx/0xd0ce988199f331a3362646973276961ceefa520f7dbbabafa2bcf12dfb306082#eventlog) | [26,660,683 / 951](https://etherscan.io/tx/0xb0c5d18ca60a723968ad66384374bb0cf5a750d01879c144d9709d111c1e7939#eventlog) |
| 28 | DODO V2 DPP | 13,397,058 | [`0x5336ede8f971339f6c0e304c66ba16f1296a2fbe`](https://etherscan.io/address/0x5336ede8f971339f6c0e304c66ba16f1296a2fbe#code) | [26,597,642 / 66](https://etherscan.io/tx/0x417dc81c9e045237f15eb65858d8c8d27b2c79bf500c8cd21c431d82431b29cc#eventlog) | [26,661,286 / 974](https://etherscan.io/tx/0x367ec98655e14dda0d6e422737bfea505dc0d38fca407fedc8e1378d75ec02f2#eventlog) |
| 28 | DODO V2 DSP | 12,269,078 | [`0x6fddb76c93299d985f4d3fc7ac468f9a168577a4`](https://etherscan.io/address/0x6fddb76c93299d985f4d3fc7ac468f9a168577a4#code) | [12,430,370 / 88](https://etherscan.io/tx/0xf7c7b64963076c4e52639d5433cef639b66d9b096cc2ab070dfe22e785298a33#eventlog) | [26,660,700 / 268](https://etherscan.io/tx/0xcfee9e35a842e245820531be247d05c6aeefafdf30e721572045b8b434aa0d19#eventlog) |
| 28 | DODO V2 DVM | 11,704,651 | [`0x72d220ce168c4f361dd4dee5d826a01ad8598f6c`](https://etherscan.io/address/0x72d220ce168c4f361dd4dee5d826a01ad8598f6c#code) | [23,103,703 / 221](https://etherscan.io/tx/0x09b7b7c0927d02a7eabc31f642bde62b53b67dc9f803a34ceb559aac7465becc#eventlog) | [26,660,708 / 1056](https://etherscan.io/tx/0x7dd9507b49ee9d833cfd074ccb8cdf8d8bb7165d4d4564deb491703f3a5f4857#eventlog) |
| 29 | Maverick V2 | 20,027,237 | [`0x0a7e848aca42d879ef06507fca0e7b33a0a63c1e`](https://etherscan.io/address/0x0a7e848aca42d879ef06507fca0e7b33a0a63c1e#code) | [20,866,972 / 14](https://etherscan.io/tx/0x0677efae4ff025dbdd72cd2f8144d8e8f45fca5d5045e2e9f939ef9b0e37f3e4#eventlog) | [26,660,684 / 1883](https://etherscan.io/tx/0x3257d6640cbec9846099373dc62f3ea47dd08a12da43c0ff3e63520f29f2c0d5#eventlog) |
| 30 | Algebra | 23,739,977 | [`0xfb8ed3485efa29a0e4bed93351dd51b59fc4b0f0`](https://etherscan.io/address/0xfb8ed3485efa29a0e4bed93351dd51b59fc4b0f0#code) | [23,740,567 / 304](https://etherscan.io/tx/0x2e8b27d2eac986234d8a0de08928b2bbbb7d9946ca965f70bfadb4b952fbe79b#eventlog) | [26,660,865 / 774](https://etherscan.io/tx/0xe057bf9cb23ca937ce5e73fd22fba8214e7acff1754fa9356e4a81933e49549a#eventlog) |

## Goliath routes

ID 33 records executions from the [Goliath venue](https://etherscan.io/address/0x4367985a63063fc970b009c6e599e9225181f551#code)
on Ethereum, starting at [block 26,122,996](https://etherscan.io/tx/0xc37129fb0e40437f476db0e5765c4cce2cf04a2946ce2306e011177518b8f38b).
In the [sample transaction](https://etherscan.io/tx/0xca85f2f84457b08c2df7945a8407405d28ea9d067412095c8e2a3cbe8f16492d#eventlog),
logs 2544 and 2545 show the WETH and USDC transfers. The reader keeps the
venue's `Swapped` at 2546. It skips a different emitter at 2549 with the same
signature. Both `factory` and `pool` carry the approved emitter address.
A pair can use different vaults. There is no pool registration, so exclude
ID 33 from pool-level volume. See the [receipt fixture](../venue-swaps/tests/fixtures/ethereum-goliath.json).

## Normalization rules

- Supernova requires an approved [custom deployer](../venue-swaps/src/deployments.rs)
  and a V3 swap with opposite deltas. Each deployer was checked with
  `customPoolByPair(deployer,token0,token1)`. The separate Algebra factory
  requires a regular `Pool` and the swap with two extra fee fields. Neither
  fee changes the signed trade amounts.
- Metric requires the creation's factory field to match its emitter. Split
  [the terminal swap's amount deltas](https://github.com/Metricxyz/pool-contracts/blob/ddf8ae0cdb2ad0041c3ff3aebc200cf488d5b0d3/contracts/interfaces/IMetricOmmPool/IMetricOmmPoolActions.sol#L46-L66)
  into signed 128-bit halves. Token 0 is high, token 1 is low and positive
  is input. Ignore the two bin fills in the fixture. The two transfers
  corroborate the single execution at log 51.
- Curve uses the factory's ordered coin array and the sold and bought
  indices from the seven-field exchange. Reject identical or missing coins.
  Only the reviewed two- and three-coin factories qualify.
- Balancer V1 creation records membership with an empty token list. Tokens
  bind after creation and can change. Use both explicit assets from each
  `LOG_SWAP`. Balancer V2 requires the canonical Vault's `PoolRegistered`
  followed by `TokensRegistered` for the full 32-byte ID in the same
  transaction. Require both traded assets in this first registration.
  Delayed registration and later asset additions have limited coverage.
- [Fluid T1](https://github.com/Instadapp/fluid-contracts-public/blob/404d73f91e6806f881f8dabeb30494f93f9e99b7/contracts/protocols/dex/factory/deploymentLogics/poolT1Logic.sol#L140)
  uses token 0 and token 1 in emitted order. Preserve the native token's
  `0xeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee` address. The direction flag
  selects the input.
- DODO requires the matching DPP, DSP or DVM registration and both traded
  assets in the registered base/quote pair. Preserve the emitted order.
  The factory also emits this event for pools added by an administrator.
  Its position establishes registration. The pool may have existed earlier.
- [Maverick V2](https://github.com/maverickprotocol/maverick-v2-examples/blob/main/solidity/src/interfaces/IMaverickV2Pool.sol)
  uses `tokenAIn` for direction and the executed input/output amounts in
  either exact mode. The requested amount can differ.

## Shared readers

The following generated modules sit under
[`substreams_abis::dex`](https://github.com/pinax-network/substreams-abis/tree/b2eba7ef2f4f18a22f7b1aa39269f0ba1a66db50/src/dex).
Each event uses `match_and_decode_strict` before venue checks.

| Family | Creation module | Execution module |
| --- | --- | --- |
| Supernova | `algebra::factory` | `uniswap::v3::pool` |
| Algebra | `algebra::factory` | `algebra::pool` |
| Metric | `metric::factory` | `metric::pool` |
| Curve | `curvefi::tricryptofactory`, `curvefi::twocryptofactory` | `curvefi::cryptoswapng` |
| Balancer V1 | `balancer::v1::bfactory` | `balancer::v1::bpool` |
| Balancer V2 | `balancer::v2::vault` | `balancer::v2::vault` |
| Fluid | `fluid::factory` | `fluid::dex` |
| DODO V2 | `dodo::v2::{dppfactory,dspfactory,dvmfactory}` | `dodo::v2::pool` |
| Maverick V2 | `maverick::v2::factory` | `maverick::v2::pool` |
| Goliath route | None | `propamm::ipropamm` |
