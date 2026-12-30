# Changelog

## [4.5.1](https://github.com/cu-e/nocterm/compare/v4.5.0...v4.5.1) (2026-12-30)


### Bug Fixes

* **app:** provide fallback emoji for Linux terminals and chats ([d1a3658](https://github.com/cu-e/nocterm/commit/d1a365896985275adaa72bad7f32c00619ae36df))
* **device-unlock:** retry rejected Windows Hello biometric tickets ([67547f7](https://github.com/cu-e/nocterm/commit/67547f73210d6ff1f5c18c5585c80cd22164255d))
* **gpui:** skip unsupported color emoji fonts on Linux ([be525c9](https://github.com/cu-e/nocterm/commit/be525c950e21ceaf17bfd258b8e105c9f7e6fd76))
* **local:** keep background commands hidden on Windows ([#84](https://github.com/cu-e/nocterm/issues/84)) ([72d5d65](https://github.com/cu-e/nocterm/commit/72d5d6587bac0ed261e38e10779c91673bfab6ab))
* **terminal:** keep joined emoji together on the grid ([802b243](https://github.com/cu-e/nocterm/commit/802b243291fc0a3fba05cb9cae23b9f474598d9a))

## [4.5.0](https://github.com/cu-e/nocterm/compare/v4.4.0...v4.5.0) (2026-12-15)


### Features

* **projects:** split workspace settings into sidebar sections ([bc6eb4f](https://github.com/cu-e/nocterm/commit/bc6eb4fec67c614ead0ec96a3971ac3e87336636))
* **ui:** complete accessible paths without submitting the form ([c113c62](https://github.com/cu-e/nocterm/commit/c113c62030cf577f75bf68bb7ce3bc3032316970))


### Bug Fixes

* **agent:** keep pasted images compact through submission ([843d53e](https://github.com/cu-e/nocterm/commit/843d53ea768c7996e966db6edd74caee2df16cbc))
* **agent:** keep sent images inline and delay preparation feedback ([602d920](https://github.com/cu-e/nocterm/commit/602d92020c560caaa99c40cf41dada093eb819ab))
* **agent:** navigate filtered models with the arrow keys ([bf55045](https://github.com/cu-e/nocterm/commit/bf55045ba1a1da38810bf8d0c92a3fd22326a5dd))
* **gpui-component:** keep popup menu highlights visible ([52ef2b9](https://github.com/cu-e/nocterm/commit/52ef2b902627343828a68952b7cd684d0f389c73))
* **gpui-component:** support stationary dialog content ([18b8f01](https://github.com/cu-e/nocterm/commit/18b8f0107edca234f1d675ef8891e08b127597ad))
* **local:** advertise inline Kitty graphics to terminal clients ([308a4bd](https://github.com/cu-e/nocterm/commit/308a4bdf5a815561d0168f052bda30b005bfb7fb))
* **local:** restore terminal colors after headless startup ([79b6094](https://github.com/cu-e/nocterm/commit/79b6094a824f4756c0f6fccaeaa0e88d1fd178fd))
* **projects:** complete workspace folder paths on Tab ([52f00d8](https://github.com/cu-e/nocterm/commit/52f00d826da7ed45259d241c3a95ddab7191551c))
* **projects:** skip deletion prompts for empty private history ([4a2b7c1](https://github.com/cu-e/nocterm/commit/4a2b7c110f127cbe1b5c24a90090e1c82bb6ef12))
* **workspace:** open inner tabs without invoking quick connect ([4e40d1c](https://github.com/cu-e/nocterm/commit/4e40d1cafc200c33f6a792ac5420bdd1df02615f))

## [4.4.0](https://github.com/cu-e/nocterm/compare/v4.3.0...v4.4.0) (2026-12-15)


### Features

* **agent:** persist explicit composer choices for new chats ([d0e0e65](https://github.com/cu-e/nocterm/commit/d0e0e6513b4023df825143844954c425a6147c63))
* **chat:** add response menus, previews and copy feedback ([4f8a63f](https://github.com/cu-e/nocterm/commit/4f8a63f019135c100eb58f71437e5e49a9c94587))
* **chat:** keep inline images in prompt and transcript order ([6ec8fca](https://github.com/cu-e/nocterm/commit/6ec8fca68e2c439f483e61f42887f3272d6d96fe))
* **projects:** add workspace tab gestures and inline path editing ([1e39da5](https://github.com/cu-e/nocterm/commit/1e39da5f69547799c1f73e52ee61f1c7eb980439))
* **tabs:** configure new sessions from a main tab bar double-click ([e3b89b1](https://github.com/cu-e/nocterm/commit/e3b89b119fe3b27c44eec94f03a20c483835b31e))
* **terminal:** display inline images, animated GIFs and SIXEL plots ([1412a2b](https://github.com/cu-e/nocterm/commit/1412a2bd38755e4c128f0b87a97413f33d947346))
* **vendor:** expose inline link hits to text view owners ([dd66de3](https://github.com/cu-e/nocterm/commit/dd66de39c5c33ff6228df26e70f247b8502365b1))
* **vendor:** track inline graphics in terminal cell metadata ([978aeb1](https://github.com/cu-e/nocterm/commit/978aeb1e3f82ba3c3696b75d8dc593bd5f54b85e))
* **workspace:** confirm closing workspaces and windows with sessions ([5a91cf4](https://github.com/cu-e/nocterm/commit/5a91cf4af6400d0434cf321616d11878ad1271d3))
* **workspaces:** manage and erase private AI history safely ([fc29574](https://github.com/cu-e/nocterm/commit/fc2957409f3152e4ca81510cda609d78bd46ccd1))


### Bug Fixes

* **agent:** recover stale sessions and show connection state ([#79](https://github.com/cu-e/nocterm/issues/79)) ([65e0825](https://github.com/cu-e/nocterm/commit/65e082570f9ab8ec0054dbd9d55f88e114344c17))
* **agent:** stabilize agent activity feedback ([#76](https://github.com/cu-e/nocterm/issues/76)) ([ca14116](https://github.com/cu-e/nocterm/commit/ca14116bc6b8206863067da49d12a0b48daaa884))
* **gpui-base:** scope panel drags to their dock area ([6bff298](https://github.com/cu-e/nocterm/commit/6bff2983de0546e47289a3190356dea45d2daa06))


### Documentation

* explain workspace history, chat preferences and image order ([87d0f51](https://github.com/cu-e/nocterm/commit/87d0f516e5a4b7f8131bf7d8925248b2c7846f87))

## [4.3.0](https://github.com/cu-e/nocterm/compare/v4.2.1...v4.3.0) (2026-12-04)


### Features

* **plugins-ui:** install external plugins in a modal ([cfc7cdb](https://github.com/cu-e/nocterm/commit/cfc7cdb54d65f1e8b858989773994fe21082459e))
* **vault-ui:** reveal passwords in the unlocked vault ([01de257](https://github.com/cu-e/nocterm/commit/01de2575d582ab56284b501b843460f3b2a75be0))
* **workspace:** extend terminal workspaces and agent context ([4bcc054](https://github.com/cu-e/nocterm/commit/4bcc05479a2ef09689fb971ab600a2e3c2912e83))


### Bug Fixes

* **agent:** preserve connection waits during human sign-in ([790fd29](https://github.com/cu-e/nocterm/commit/790fd29763011d695a1c0c4594ff3d2eb9beafc8))
* **agent:** track autonomous provider turns in the composer ([#69](https://github.com/cu-e/nocterm/issues/69)) ([83a4cda](https://github.com/cu-e/nocterm/commit/83a4cdafb9c11ed585a98585aa98946845e1be68))
* **gpui:** preserve tab geometry during drag ([5a8a8ca](https://github.com/cu-e/nocterm/commit/5a8a8ca039abce82bc99c4b5fcad179164194872))

## [4.2.1](https://github.com/cu-e/nocterm/compare/v4.2.0...v4.2.1) (2026-12-03)


### Bug Fixes

* **deps:** replace chrono in application time paths ([8affb09](https://github.com/cu-e/nocterm/commit/8affb09b44c14c9bab0b75efe6ac011e053c45fd))
* **deps:** update url and curve25519-dalek ([aa13694](https://github.com/cu-e/nocterm/commit/aa1369477679a4630d97e7fb9f1f6a31ecaf2680))


### Performance

* **agent:** streamline chat streaming and attachments ([2e6908f](https://github.com/cu-e/nocterm/commit/2e6908f63d031dafa00e609537dd93e34b96dcf0))
* **connections:** streamline catalog and hub synchronization ([3d6e392](https://github.com/cu-e/nocterm/commit/3d6e3927f2744b5a0f2410cfac0e2bbd3b570177))
* **files:** bound explorer and container presentation ([74ac8ad](https://github.com/cu-e/nocterm/commit/74ac8addc0d8f43784948b2a470fd20b663578f3))
* **gpui:** drive selection scrolling with window frames ([714a14e](https://github.com/cu-e/nocterm/commit/714a14e693c218b23b6b5110c08e3eb15919aafe))
* **monitor-ui:** reduce collection and graph work ([963fceb](https://github.com/cu-e/nocterm/commit/963fceb83576cdb6f62269addb0aaec0813cd5e6))
* **plugin-host:** reduce guest execution and render overhead ([fe998ce](https://github.com/cu-e/nocterm/commit/fe998ce1f7f99ea27460c46bddd5c197bec4f085))
* **settings-ui:** avoid repeated settings and theme projections ([2fafcc1](https://github.com/cu-e/nocterm/commit/2fafcc1a37b0244f797e78a00e7cc3e5da1e49a2))
* **ssh:** streamline transport and native process work ([0d24efc](https://github.com/cu-e/nocterm/commit/0d24efce1e3ab5a9850d5a0a20c498b062241b69))
* **terminal:** reduce input and scrollback processing ([f2f01eb](https://github.com/cu-e/nocterm/commit/f2f01eb59cfb187baff0dce0ecf70411667f60d6))
* **ui:** virtualize chat history and reuse terminal render work ([74d043f](https://github.com/cu-e/nocterm/commit/74d043faec2d8170bb8e480da4366b93c3c4beee))
* **vault-ui:** reduce credential and device unlock overhead ([f19ef1c](https://github.com/cu-e/nocterm/commit/f19ef1c602ff549ee9f591932593eddf2e89af0d))
* **vendor:** optimize rendering and terminal primitives ([c19ffef](https://github.com/cu-e/nocterm/commit/c19ffef33c0116b7f444f3adcda83e64a5482cad))
* **workspace:** streamline layout and tab publications ([f4066e4](https://github.com/cu-e/nocterm/commit/f4066e448449c85b4ed98dbb69a04242e838fd6a))


### Documentation

* **agents:** commit verified task changes autonomously ([c5cf3a7](https://github.com/cu-e/nocterm/commit/c5cf3a77dc6f095d9985565753a65ee1fff4b6cd))
* **agents:** enforce post-change performance review ([f605a74](https://github.com/cu-e/nocterm/commit/f605a74810ffe29369164bc8fa1afa4ef4e5a828))
* **architecture:** record optimized ownership contracts ([d1fa21e](https://github.com/cu-e/nocterm/commit/d1fa21e87a6cdac6ee1073dc25f315b08aed077f))
* **plugin-sdk:** fix context documentation link ([2d210f6](https://github.com/cu-e/nocterm/commit/2d210f6537474cdfaecce499218d4fc8b522f903))

## [4.2.0](https://github.com/cu-e/nocterm/compare/v4.1.1...v4.2.0) (2026-11-15)


### Features

* **agent:** copy conversations from the chat title menu ([ee01c68](https://github.com/cu-e/nocterm/commit/ee01c686d0834a810ac2590359d39d6d09e7b018))


### Bug Fixes

* **acp:** clear authentication timeout on the retained reader ([c4f298c](https://github.com/cu-e/nocterm/commit/c4f298c9f0f1dab6f7cf75baa54ddd717f465d9a))
* **agent-runtime:** retain larger conversation histories ([3b000e9](https://github.com/cu-e/nocterm/commit/3b000e9f261031306969fe98065d5b936ea3be6a))
* **agent:** contain nested transcript scrolling ([547598d](https://github.com/cu-e/nocterm/commit/547598dd5d050491bd4361f3293fb237a0fb9b7b))
* **agent:** keep attachment choices stable across session updates ([70e5c23](https://github.com/cu-e/nocterm/commit/70e5c2373307e45f7d931727fe650678f7c179eb))
* **deps:** use patched native transport dependencies ([#65](https://github.com/cu-e/nocterm/issues/65)) ([98e48bf](https://github.com/cu-e/nocterm/commit/98e48bf4c834d03b64f5a89e7ab5b83aff84b263))
* **gpui:** preserve relative wheel geometry in virtual lists ([9faa00b](https://github.com/cu-e/nocterm/commit/9faa00bf513b03e408d133617bed57b9f8daba1b))
* **localfs:** retain native Windows directory capabilities ([55074a8](https://github.com/cu-e/nocterm/commit/55074a84655a14dc57483901af7d3a476afbe5af))
* stabilize agent chats across native sessions ([765be46](https://github.com/cu-e/nocterm/commit/765be46d57011f1e2e645ec0eaf378643591cc30))

## [4.1.1](https://github.com/cu-e/nocterm/compare/v4.1.0...v4.1.1) (2026-11-10)


### Bug Fixes

* save new chats, find npx and hide agent consoles on Windows ([#59](https://github.com/cu-e/nocterm/issues/59)) ([a1d4e62](https://github.com/cu-e/nocterm/commit/a1d4e62ef2f314ef61c02755fd9e2613a95120c6))

## [4.1.0](https://github.com/cu-e/nocterm/compare/v4.0.0...v4.1.0) (2026-11-10)


### Features

* ship user plugins in every build ([#54](https://github.com/cu-e/nocterm/issues/54)) ([83ec876](https://github.com/cu-e/nocterm/commit/83ec876bc7c7cc07634ac8a9e2c319f3751e19f5))


### Documentation

* **plugins-ui:** stop linking public docs to the private describe ([#57](https://github.com/cu-e/nocterm/issues/57)) ([067e067](https://github.com/cu-e/nocterm/commit/067e067944a7aa5d16e80d183f1bbdb3bd3064b4))

## [4.0.0](https://github.com/cu-e/nocterm/compare/v3.3.0...v4.0.0) (2026-11-10)


### ⚠ BREAKING CHANGES

* hub chats run on the hub and use the agent chat UI; the device-side Cloud code, the node session transport, the session lists and the sessions panel are removed, as is the account server choice. The chat journal format is version 8. workspace::SwapSides is replaced by the Window → Layouts → Swapped sides layout, and Ctrl+E / Cmd+E reach the terminal instead of swapping the side panels.

### Features

* agent access connects with saved credentials; profiles have one space ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-chat:** refuse file transfer calls until execution is wired ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-chat:** run agent file transfers with paired approvals ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-engine:** install runner-bound provider credentials ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-engine:** offer the model only an allowed set of tools ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-engine:** renew provider leases and add the broker endpoint ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-runtime:** supply transfer requests to chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-tools:** publish admitted initial sessions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-tools:** reuse connected terminals for allowlisted servers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-tools:** run file transfers for headless runs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** a Servers control for Cloud chats and bound servers in history rows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** add the Cloud tab to the new-agent menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** attach a hub chat's servers from the attach menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** attach files of any kind with the paperclip ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** describe file transfer approvals and tool inputs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** draw one composer and footer for Local and Cloud chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** every window lists every chat; a resting chat moves to the window that opens it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** file tools for attached terminals that run no programs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** list a hub's Cloud chats in the history column ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** open Cloud chats from the Cloud menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** open the chat of an online-only agent on the own runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** present captured conversations in the shared panel ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** separate local and server chats in a hub window's history ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** stop and remove a seat from its agent row ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ai:** add file transfer tools to the terminal catalog ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** add Layouts and Panels submenus and the plugins reference ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** add Noct brand mark and default themes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** add nocterm plugin dev ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** add the Servers page and Hub commands ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** compose the Cloud chat launcher ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** compose the layout editor into Appearance ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** compose the Plugins page and plugin settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** compose the wasm runtime for user plugins and plugin check ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** compose user plugins into windows, menus and check command ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** dial hub routes through the hub links ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** follow the hub account for the vault and profiles ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** give a hub window the account's connections and vault ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** hold user plugins in safe mode and until the user allows them ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** inject the system clock ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** list plugin settings in the plugins reference ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** open and switch hub windows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** open windows in a local or hub environment ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** reattach hub sessions of restored windows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** remove the swap-sides shortcut ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** restore window environments after restart ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** share the transfer runtime with agents ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** show the account's spaces and announce a refused change ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** store plugin records and data ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** wire the agent hosts observer and agent access ports ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents-model:** add the Cloud chat launcher port ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents:** add the Cloud agents model and catalog service ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents:** answer bound Cloud chats' certificate requests while unlocked ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents:** route offline-off personal agents to the own runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents:** stop and remove seats, state the web panel url ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-chat:** allow a queued run to use the model ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-chat:** handle captured tool approval answers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-chat:** show a Cloud tool row with the core's title and typed outcome ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-chat:** show sent prompts as pending until the runner accepts them ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-conversation-model:** add the neutral Cloud conversation model and port ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-conversation-model:** bind a Cloud chat to servers and run prompts on one ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-conversation-model:** say a chat is Opening before its first round ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-model:** admit chat SSH bindings and certificates ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-model:** derive runner chat summaries from journaled facts ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-model:** grant transfers through the execution bit ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-model:** open a chat when its key is admitted ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** announce deleted chats to the hub for retirement ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** broker original-run sessions on the native runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** claim a chat's writer on key admission ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** journal v7 summary rows and coordinator summary publication ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** keep chat SSH keys in journal v8 and run their transitions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** let the runner relax approval for contained targets ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** list a bound chat's servers in its summary ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** persist the outbox retry horizon (journal v6) ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** seal the chat SSH row under its own journal class (journal v9) ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** supply native timer and captured identity IDs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-runner:** wake runs parked for provider access ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud:** persist captured account conversations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-io:** keep the replica state in a private file ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-model:** place profiles in a space and move them ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-model:** reconcile profiles with a replica ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-model:** report a locked replica ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** move a profile's secrets with it between spaces ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** place profiles in a space, roll back a refusal ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** replicate profiles ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** show a locked account ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** a group's button opens every connection of the group ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** announce connected sessions to an observer ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** choose, create and import vault keys in the editor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** install connections kept only in memory ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** keep a typed password in the window's vault and drop the unsaved agent servers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** offer the agent servers this window has not saved ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** show organization sections and choose a space ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** show the account state above the list ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **core:** add a one-line error cause chain for log records ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **core:** define the wall-clock contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **core:** read bounded regular files without following links ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **design:** let the sidebar widen as far as the agent panel ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **files:** offer transfer counts to plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **files:** show relayed copies in transfer activity ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* hub chats run on the hub and use the agent chat UI ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* hub chats, managed agents and user plugin toolbars ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-agents:** follow agent and server changes of a hub ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** adapt the Cloud agents ports over the hub contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** admit persistent runner inbox commands ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** answer fresh runner head probes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** attach terminal tabs to hub sessions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** confirm administrator keys before opening groups ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** confirm administrator keys through a narrow port ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** create and list Cloud chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** give each trusted server its own CA principal with the contract CA ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** import bounded public runner setup documents ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** journal file transfer tool calls ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** keep own-runner agent keys and carry provider grants ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** keep the account keyset and an encrypted cache ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** lease a personal agent's key to the own runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** list and revoke account devices ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** map chat SSH grants, events and certificates for the runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** move credentials between the personal vault and a group ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** offer a new recovery key while one is unconfirmed ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** open relay streams ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** open the account keys at sign-in and recovery ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** persist and republish chat key grants ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** reach hubs through the contract with device credentials ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** read failure codes and provider kinds from the contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** report closed account keys as locked ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** restore account Cloud trust and runner catalogs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** resume a Cloud command kept across a restart ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** retain runner authority across token rotation ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** run Cloud chats on the contract device core ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** seal a provider lease to a verified runner boot ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** send a provider lease to a chat without a window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** send publication retry horizons and retire deleted chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** serve group profiles and credentials of organizations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** show the organization name the hub sends in Cloud ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** sign, seal and publish runner chat summaries ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** store the agent SSH CA and trust registry as E2E data ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** wake a chat's seat with the core's WakeSeat ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** add an optional colour to a known server ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** add hub addresses, trust rules and access ports ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** add the account devices port and its fake ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** add the account server and the account key states ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** add the agent host trust and chat grant ports ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** name the environment a window shows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** remember the organization and sessions of a hub window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** report the id of a session that a terminal starts ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** add environment menu, sign-in dialog and sessions panel ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** add the agent access tab to the Servers page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** add the Cloud agents tab to the Servers page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** ask for the instructions of a personal agent again ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** confirm administrator keys on the Servers page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** keep the recovery key step open until it is saved ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** list and forget pinned pool keys ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** lock and unlock the account keys in Agent access ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** manage known servers in settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** open the selected session with Enter ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** remember and reattach the sessions of a hub window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** show per-model usage in the Cloud agents tab ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** sign in again to a known server from its window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** sign-in steps for account keys and the account server ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** split the Servers page into a list and tabs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** switch a window between this computer and a hub ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** add the hub registry, connection status and sign-in service ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** choose the server that keeps the account ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** list and confirm the pending administrator keys of a hub ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** offer account devices through the registry ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** prefer a remembered organization in a hub window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** reach the agent SSH CA through the hub service ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** redraw the Servers page when account keys open or close ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** rename, recolour and safely remove known servers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* integrate cloud chat execution and desktop foundations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **layout-ui:** edit the bar in its preview by drag and menus ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **layout-ui:** edit the status bar and panels in Appearance ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **layout-ui:** show the host's facts for user plugin items ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **local:** contain cloud tool child processes on Linux ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **local:** integrate contained interactive shell sessions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **local:** read the local wall clock ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **monitor-ui:** anchor the host monitor popover to its zone ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **monitor-ui:** declare the status bar metrics as plugin settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **monitor-ui:** offer the monitor reading to plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-abi:** add the guest call ABI and its wire types ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-api:** add the user plugin contract and declarative runtime ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-api:** declare the wasm runtime and the code package format ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-api:** type the manifest keys of the surface ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-enablement:** add the plugins settings section ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-enablement:** add the user plugins switch to [plugins] ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-enablement:** keep user plugin ids out of the plugins section ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** add session-only records and data ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** add the plugin host, broker and per-plugin data ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** count code runtime faults toward the disable limit ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** expose installed plugins to the shell ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** remove a plugin's data on its own ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-model:** add the plugin set of both tiers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-model:** add user plugin tiers, ids and the clamp ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-model:** declare plugin settings schemas ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-model:** mark a plugin set as held or as a developer's ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-packages:** add the session package store ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-packages:** read a package directory for the check command ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-packages:** read, hash, store and remove user plugin packages ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-packages:** read, store and check wasm packages ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-ports:** add observation and effect ports for user plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-ports:** say which capabilities a provider record provides ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-sdk:** add testing::Host over the real ABI ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-sdk:** add the example code plugin, its guest test and guide ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-sdk:** add the guest SDK, view builder and export macro ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-sdk:** re-export Effect, so a plugin's tests can read its effects ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-sdk:** re-export what guests need for requests and views ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-view:** draw validated plugin views in a host frame ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-view:** mark developer plugin frames ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-wasm:** run code plugins on wasmi within resource limits ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** a compact plugin detail with folded lists and removal in a dialog ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** add the Plugins settings page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** add the User section behind the user feature ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** confirm before removing a plugin or its data ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** install plugins from a button or the plugins folder ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** link a plugin to the status bar editor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** list external plugins with the built-in ones, with one switch ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** offer the development plugin with a DEV consent ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** show the allow switch and why user plugins are held ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** a plugin's terminal tab can serve files to the explorer and AI chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** a plugin's terminal tab carries the plugin's bar along one edge ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** a plugin's toolbar keeps to its own tabs and the user places it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** arrow-left and chevron-left glyphs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** build plugin views from the application's own components ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** charts in plugin views, toolbars that know their axis, and toolbar moves that apply ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **projects:** add folder workspaces with scoped chat history ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **projects:** support container-backed workspaces ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** add the managed mode with a bounded stdin boot document ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** approval never trusts the runner's contained targets ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** bind chats to reachable servers and sign in with their certificates ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** compose the execution runtime for the daemon ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** narrow tools, limits and spend by the boot policy ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** publish chat summaries from the delivery sweep ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** read chat access frames from the host ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** read the agent policy from boot v2 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** relay agent transfers through a remote-only runtime ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** run managed tools through the host broker ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** run prompts on bound servers and read boot v3 with the contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** send the agent's instructions as the managed system prompt ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** supervise persistent Cloud control-plane sessions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **session:** add Event::Restore for the screen of an attached session ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **session:** add pipelined remote read batches ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **session:** route the first hop through a hub relay ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **session:** sign in with a key kept in the vault ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **settings-ui:** open a settings page at an anchor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **settings-ui:** scroll to a section of a settings page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh-keys:** derive the raw Ed25519 public key of a seed ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh-keys:** issue agent certificates from a personal user CA ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh-keys:** parse, normalize and fingerprint SSH keys ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** authenticate with a key kept in the vault ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** dial the first hop through a relay stream ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** edit authorized_keys through the user's session ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** sign a runner in with a chat's in-memory key and certificate ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** sign in with a vault key and its user certificate ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** answer vault key requests from the vault only ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** derive an installation with other credentials ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** expose the connection filesystem to consumers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** open tabs on an attached session ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** restore the screen of an attached session ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* toolbars for plugins, and requests, timers and terminals for user plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfer-runtime:** relay between remote hosts and run remote only ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfers:** add relay requests, endpoints and owned transfer books ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** anchor status bar popovers to a zone ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** compose settings pages from owner sections ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** find the settings of user plugins through the directory ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** let plugins post and read their own notices ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** let settings pages reveal an anchor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** offer a Nocterm hub as a proxy ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** render plugin settings forms from schemas ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault-ui, connections:** search saved passwords and add one in a dialog ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault-ui:** answer vault key requests and list keys by fingerprint ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault-ui:** install a vault for the windows that use it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault:** bind a credential to an SSH public key ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault:** mark group credentials and refuse writes to read-only ones ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault:** report offline and unsupported operations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault:** saved passwords sign in to the servers they list and are managed by name ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vendor:** expose native input document revisions ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **vt:** reset an emulator in place and keep its generation counting ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-layout:** edit layout presets on the current settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-layout:** keep disabled plugins out of resolved layouts ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-layout:** let panels stand alone and users make groups ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-layout:** read layout presets from settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-set:** remember the environments of open windows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-set:** save what a hub window keeps of its server ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace-ports:** add the terminal files port ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** add a title-bar slot for the environment menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** add the clock plugin ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** add the status bar context menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** anchor widget popovers to their zone ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** apply plugin enablement live in every window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** centre the status bar and order shrinking ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** collapse overflowing status bar items into a menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** give the title bar an environment slot ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** lay out panel columns in the order of the bar ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** list the placed panels for the window menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** name a developer session's panels with DEV ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** offer the workspace kind to plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** read plugins through a source of both tiers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** replace the swap-sides action with a layout ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** switch layout presets from the window menu ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** ban the wasmi auto-dispatch feature in every member ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** check plugin crate isolation ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** check the plugin ABI golden file and document the ABI ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** generate the manifest schema and check the plugin guide ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** generate the plugin API reference for authors ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** generate the plugin API surface ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** keep guest-only crates out of the app closure ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** let the plugin host notify its observers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** limit the hub contract and protocol SDK to hub-io ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))


### Bug Fixes

* **agent-chat:** approve a transfer card for its terminal pair ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-chat:** box the rejected transfer call ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-chat:** count snapshot capacity like the retained snapshot ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-runtime:** gate the test-only work bytes export ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent-runtime:** read provider usage only through ACP ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** enforce bounded conversation work ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** make the Cloud tab a plain list of agents ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** offer Cloud agents only in the window of their hub ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** show a locked hub account as an actionable notice ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ai:** grant transfers per terminal pair ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ai:** refuse control characters in transfer paths ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** fence background SSH host preparation by source ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** keep remembered servers that are unavailable for one run ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* apply plugin effects after the host's update and refresh after the workspace's ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** publish held and developer sets and test a safe-mode edit ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** report the current revision when the vault is switched ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** retain asynchronous plugin publication workflows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** satisfy clippy after merging the hub branches ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** show the sessions panel first in a hub window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** stop polling user widgets the bar does not draw ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **app:** word a personal refusal as the event docs describe it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-agents:** one start per agent, retry a failed start ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-chat:** keep a chat live when its runner does not answer ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **cloud-model:** name the kind of record a projection refusal rejected ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-io:** isolate DNS work and reuse HTTP connections ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-model:** read a move between scopes as a move ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** copy a secret other profiles still use ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** keep a requested move through interruptions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** keep every profile when an account is stopped ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** keep the cursor behind a refused remote change ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** reject unbounded replica feeds ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** retry transient flag acquisition failures ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** share secrets with a group only on request ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-store:** take an account's profiles off on detach ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** act on a folder only within the clicked scope ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** apply the chosen space as part of the save ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** keep the debt ratchets and the actions reference green ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** keep vault key state in its owner and Import in view ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** list a lost organization's connections read-only ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** move a saved connection only after its save ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** offer unsaved agent servers once the account's list arrived ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** say a saved secret is shared with an organization ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** share a secret when saved with the note shown ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** warn beside the save before sharing a secret ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **containers-service:** subscribe before acquiring snapshots ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **core:** reject serialization before publication side effects ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **core:** reject stale settings and profile publications ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **deps:** take the security fixes of rustls, tokio and webpki-roots ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-agents:** list a hub's agents and servers again after a failure ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** bound account publication and retire removed sources ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** coalesce lossy agent catalog hints ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** copy a shared secret under a new id ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** decode transfer arguments in their own function ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** erase the account cache and keys of a revoked device ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** fit the inference grant in the prompt's window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** hub chats no longer freeze the app and start on their first message ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** keep one client per hub and lock off the worker ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** keep one retry horizon per publication ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** never provision a seat when opening a chat ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** preserve bounded monotonic vault snapshots ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** refuse a too short password as wrong credentials ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** retry a start while the seat is still being deleted ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** serialize source clock observations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** sign in through the derived login value ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** skip a deleted record when reading a group's secret ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hub-io:** wake a managed chat's seat before it delivers a prompt ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** forget the account server when the server is removed ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-model:** read window records one by one and keep unopened ones ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** ask to update an outdated server, not Nocterm ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** build the test workspace with the hub's change feed ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** keep the window ports private behind a constructor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** make the Servers page findable by the tests of the app ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** read the workspace after it created the sessions panel ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** reattach remembered sessions in their own organization ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** report a server that cannot be removed ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs-ui:** save a server name through the shared settings field ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** keep the organization chosen while a read runs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** refuse a sign-in to a server that is listed already ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* keep the plugins folder apart from the plugin host's files ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **keymap:** offer the hub commands in the palette ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **keymap:** publish bindings through retained persistence ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **layout-ui:** drops land where the pointer aims and never freeze the editor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* let a window's plugin terminals go with the window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **local:** build local commands on Windows and macOS again ([#52](https://github.com/cu-e/nocterm/issues/52)) ([11b5265](https://github.com/cu-e/nocterm/commit/11b526587458ee81063277499a9fa981ad9ab8dd))
* **local:** finish PTY sessions when the leader exits ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **local:** prepare workspace shells on bounded native workers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* make agent workflows portable and proportional ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-enablement:** keep a switched-off plugin when the list is full ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-host:** retain prepared instances through publication ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugin-packages:** retain immutable consented versions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** await admitted management operations ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins-ui:** keep the detail's fold state private and its tests under the line limit ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** a plugin terminal reports a clean prompt to AI chats ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* preserve virtual list height estimates across layout changes ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **projects:** remove flex_1 from server label ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* resolve clippy findings in cloud-chat crates ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** an unknown session target stays unsupported with or without consent ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** create the inbox cursor when a runner is initialized ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** create the tool workspace on first start ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** drain transfers and sessions under one deadline ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** read the control channel without the stdin buffer ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** renew expired access before the boot announcement ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** report the cause chain of a failed start ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **runner:** size the ingress pool for one inbox read ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* satisfy test-support policy and view-field ratchets ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **snippets-ui:** every snippet row reaches the panel's right edge ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** preserve terminal admission and retry SFTP setup ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** serialize cooperating authorized keys edits ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* tell user plugin panels and toolbars when they are shown ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **themes-registry:** bound scans and recover interrupted installs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **themes-registry:** open discovered files without following links ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfer-runtime:** finish a pending write before cancelling ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfer-runtime:** name the failing side of a relay ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfer-runtime:** share capacity across independent batches ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfers:** refuse empty remote path components ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **transfers:** refuse relative local transfer paths ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** coalesce theme browser background requests ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ui:** publish plugin availability transitions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vault-ui:** sign in again when a hub's keys are not on this device ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vendor:** draw the window content uncached again ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **window-layout:** keep the user entries a held run cannot show ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **window-set:** keep unopened windows and a newer document ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** keep focus when hiding a group that does not hold it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))


### Performance

* **agent-storage:** read catalog metadata from transcripts ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** cache the chat footer to its content ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** draw the transcript and history as cached regions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** keep each message's parsed markdown per row ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** show queued messages on the first frame ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **agent:** skip redundant notifies and resolve agents once per render ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections-model:** index profiles during reconciliation ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **connections:** prepare visible rows on semantic changes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **containers:** share host watches and filter listing refreshes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **files:** publish transfer projections on native changes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **layout-ui:** bound retained layout edit history ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **monitor-service:** share collection by captured executor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **project-container-fs:** batch acknowledged upload writes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **project-model:** validate decoded catalogs once ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **projects:** redraw panels on search text changes only ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **ssh:** pipeline SFTP download reads ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **store:** notify once for an optimistic write ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** pause inactive cursor timers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **terminal:** reuse bounded search navigation work ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **vendor:** cache gpui views and keep list estimates ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **vendor:** cache views to their content and cache dock tab groups ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **vendor:** draw the window content as a cached view ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **vendor:** reuse cached views nested in a redrawn cached view ([2cbede6](https://github.com/cu-e/nocterm/commit/2cbede657ec5ef60d14c1567f5dbf62a4aa2964b))
* **workspace:** cache status bar widgets and keep tab groups current ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** cache the tab surface so sidebar redraws reuse it ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **xtask:** reuse parsed architecture inventories ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))


### Documentation

* add the hubs user guide and link it from the README ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** keep SSH keys in the vault and record the boundary ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** lease a personal agent's key to the own runner ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record agent file transfer through the shared runtime ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record Cloud chat creation protocol ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record desktop binding, answering and bound-server prompts as ADR 0139 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record profile replication ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record the hub as a route step ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record the hub client's device transport and resumable commands as ADR 0138 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** record the managed runner agent policy ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** show one environment in a window ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **adr:** supersede window environments with ADR 0099 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **architecture:** regenerate the dependency reference ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* centralize integrated verification policy ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* correct ADR 0098 on skipped entries and the Booted field count ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **deps:** regenerate third-party notices ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe agent file transfers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe bounded publication and work ownership ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe Cloud agents and managed pools (ADR 0120, 0121) ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe container filesystem ownership ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe hub environments in the layer notes and the overview ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe hub windows ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe managing servers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe the status bar and panels editor ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* describe the status bar overflow menu and zone anchors ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* fix ADR 0097 references ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* fix the links that failed rustdoc in CI ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** describe account keys, recovery and the account server ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** describe confirming administrator keys ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** describe group connections and passwords ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** describe remembered hub windows and their reattach ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** describe sessions remembered with their organization ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **hubs:** say where unsent connections go when switching accounts ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* match the hub docs to the labels of the interface ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** add example declarative plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** add the preview plugin guide and feature DoD lines ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** record the code runtime decision (ADR 0091) ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **plugins:** record the start gate and the compatibility promise ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **project-providers:** clarify adapter contract invariants ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record attached sessions in ADR 0095 and the layer notes ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record built-in panels and widgets as system plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record layout presets as app-wide settings ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record one plugin model with separate trust tiers ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record panel groups as the owner of side panels ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record per-server CA principals and runner certificate sessions in ADR 0137 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record plugin enablement and the Plugins page ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record project adapter ownership ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record project terminal contract ownership ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record runner chat summaries and journal v7 in ADR 0135 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record shared bounded contract ownership ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record standalone panels and the preview editor in ADR 0094 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the device side on the contract core in ADR 0136 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the gated hub test in AGENTS.md and the README ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the hub contract boundary in ADR 0096 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the plugin host ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the plugin SDK and developer sessions ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the user plugin contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the wall-clock contract ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record the zoned status bar ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record window environments in ADR 0097 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* record window restore in ADR 0098 ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **reference:** regenerate the plugins reference ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* regenerate the action and dependency references for hubs ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* regenerate the plugins reference for the sessions panel ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* toolbars, and requests, timers and terminals for user plugins ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))
* **workspace:** drop the environment menu slot from the UI note ([8135943](https://github.com/cu-e/nocterm/commit/8135943856605b1dd19803f94411210feb9451da))

## [3.3.0](https://github.com/cu-e/nocterm/compare/v3.2.0...v3.3.0) (2026-10-20)


### Features

* **agent:** add animated thinking indicator ([4943824](https://github.com/cu-e/nocterm/commit/49438242f28c3022d2f28928b31dcb97f36bddfb))
* **agent:** copy and highlight fenced code in chat replies ([2308f88](https://github.com/cu-e/nocterm/commit/2308f889131bf26797059a26c71a38576c736b0d))
* **connections-model:** store and resolve profile jump hosts ([fe21b82](https://github.com/cu-e/nocterm/commit/fe21b8218e72b4c2185d6597ccd26fc4a6748983))
* **connections:** edit jump hosts and resolve them when opening ([1d0689e](https://github.com/cu-e/nocterm/commit/1d0689e483a5cf2959d570cb7e1fb2b9d6cff955))
* **session:** add jump host route values to the session contract ([7ecaf50](https://github.com/cu-e/nocterm/commit/7ecaf506f8083d0ac6e755f3447c2726d6a5c079))
* **ssh:** establish sessions through jump hosts ([19670e0](https://github.com/cu-e/nocterm/commit/19670e09bc29c3a4ed02b041469a09b085cdc4aa))
* **terminal:** label jump host prompts and use hop credentials ([3c80948](https://github.com/cu-e/nocterm/commit/3c80948878395fe880fe8351cfa345b8a36a9cfd))
* **workspace:** carry resolved jump hosts in session specs ([6337f67](https://github.com/cu-e/nocterm/commit/6337f67eae7605448043e0cbf40ab2352554bfc3))


### Bug Fixes

* **agent-usage:** read Claude plan limits from the account ([bba1b18](https://github.com/cu-e/nocterm/commit/bba1b188c7cbce63ba86febe5cd9248c7b85d979))
* **agent:** end a removed chat's queue edit before it leaves the roster ([e6aa903](https://github.com/cu-e/nocterm/commit/e6aa90358e6f2fe07c7b6e1392a5a887d45e3738))


### Documentation

* **agent-chat:** record chats below the panel in ADR 0063 ([b1151b5](https://github.com/cu-e/nocterm/commit/b1151b5d8c6397411f6473c9be59fc24ea6da2d2))
* record procedure skills and early structural signals ([f8d0b2c](https://github.com/cu-e/nocterm/commit/f8d0b2c786be6b563efca95f6bb95498423db672))
* record SSH jump host routes ([5d96600](https://github.com/cu-e/nocterm/commit/5d96600fa40ab701fa41228321fa6d70a1c6a0e0))
* trim agent instructions and drop stale checks ([b88a65e](https://github.com/cu-e/nocterm/commit/b88a65eec70d940d4aaaba7bd566cd7d5e4c03e9))
* **vault-broker:** add the crate ownership card ([955c36d](https://github.com/cu-e/nocterm/commit/955c36d131c7b927ab5f32886e0824b595dbf000))

## [3.2.0](https://github.com/cu-e/nocterm/compare/v3.1.0...v3.2.0) (2026-10-19)


### Features

* **agent:** reconnect dropped server terminals on demand ([af5d3c5](https://github.com/cu-e/nocterm/commit/af5d3c5203a4e86b5e70172f5d05da6a551551a7))
* **agent:** remove queued messages ([117a7b4](https://github.com/cu-e/nocterm/commit/117a7b43bd292ca896e89b568aefd30638817082))
* **xtask:** limit the agent protocol SDK to its adapters ([8d51c29](https://github.com/cu-e/nocterm/commit/8d51c29b569553cd3ea4349cc941af4bd717c9da))


### Bug Fixes

* **acp:** gate Unix-only managed launch helpers for other targets ([8eb0b7f](https://github.com/cu-e/nocterm/commit/8eb0b7f6dc18378ec16eaf21cfc2fc0c82d8adda))
* **acp:** preserve taskkill error sources ([5d10726](https://github.com/cu-e/nocterm/commit/5d1072680e15644ccf22e64c0f897c3a7399c7b9))
* **agent-runtime:** ignore events of a released connection ([f18c221](https://github.com/cu-e/nocterm/commit/f18c2214895254d3ab54b00d841bf02087e4343d))
* **agent-storage:** gate Linux-only replay failures for other targets ([f48c0b3](https://github.com/cu-e/nocterm/commit/f48c0b3f76936dd730f5fdf5ff388e236e7ff60b))
* **agent-storage:** keep original faults of managed replay creation ([4fde2fc](https://github.com/cu-e/nocterm/commit/4fde2fcabb8fab36c89fcef54089c0050ad8d5ca))
* **agent:** connect saved chats when they are shown ([714d3c3](https://github.com/cu-e/nocterm/commit/714d3c356b5bc508b510f395aacc633bc24a771b))
* **agent:** fit the open button in the attach menu ([bb5df39](https://github.com/cu-e/nocterm/commit/bb5df397aecd7a44a5af8fa735db957e0c2afd65))
* **agent:** keep each chat's configuration across sessions ([5d2b7d2](https://github.com/cu-e/nocterm/commit/5d2b7d2fddebdab008ef54cb012df1ac56d1e522))
* **agent:** preserve accepted reconnect dispatch order ([e6a9e66](https://github.com/cu-e/nocterm/commit/e6a9e66f976e7bc9e3a8b0af0a3ce814d2bb9dbb))
* **ai:** preserve workspace and sandbox native causes ([48ef259](https://github.com/cu-e/nocterm/commit/48ef259ed821cece1f0addee8c69ee102107d869))
* **core:** prepay the ancestor list of cold private directories ([1a329d3](https://github.com/cu-e/nocterm/commit/1a329d3272233aba57445aae798a09d812f986a7))
* **core:** retain concrete owned codec error sources ([4e4cfc4](https://github.com/cu-e/nocterm/commit/4e4cfc45fde4eaceb0cba465349de21104fcc6a5))
* **files:** preserve directory transfers through native ports ([765d7a8](https://github.com/cu-e/nocterm/commit/765d7a8315e288f943c78c42b0dbad8ae0b95213))
* **store:** publish append status through public handles ([b8b21df](https://github.com/cu-e/nocterm/commit/b8b21df6469f2f845e759071445b74eed02f1820))
* **store:** retain bounded wake across recording idle periods ([d6a88e5](https://github.com/cu-e/nocterm/commit/d6a88e53952e48a9e46fbe7c5562ae7c29030f0c))
* **terminal:** retain credential association error sources ([a54d23f](https://github.com/cu-e/nocterm/commit/a54d23fb7cea595cf19a129c1acc12710d3de5b5))
* **ui:** preserve checked settings text submissions ([9068d7a](https://github.com/cu-e/nocterm/commit/9068d7ae94d51fb17acec13e32cc8d034df3cbcf))
* **xtask:** resolve implicit prelude types in symbol ratchets ([43063e6](https://github.com/cu-e/nocterm/commit/43063e674b4cb847a91e97c8640579ba44bdca10))
* **xtask:** resolve implicit prelude types in symbol ratchets ([256a821](https://github.com/cu-e/nocterm/commit/256a82179368411ff11165e4309b4a8a7033c15b))


### Documentation

* align agent guardrails with the integration workflow ([5db9f64](https://github.com/cu-e/nocterm/commit/5db9f646a011b9f5112fc342992b61c077721885))
* **architecture:** describe crate ownership and invariants ([3f0ab91](https://github.com/cu-e/nocterm/commit/3f0ab91958d74413bc8d8d6e5803fe38350ad2ed))

## [3.1.0](https://github.com/cu-e/nocterm/compare/v3.0.0...v3.1.0) (2026-10-09)


### Features

* **agent:** connect shown chats and recover failed sessions ([4046980](https://github.com/cu-e/nocterm/commit/4046980d6a7d750db40e00b28d56d98c633d0f3e))


### Bug Fixes

* **agent-runtime:** load history on demand and order quit persistence ([940bd7b](https://github.com/cu-e/nocterm/commit/940bd7b6831c429be1e265394c0d8104ce3fad06))
* **agent:** decode historical tool wrappers tolerantly ([b43791d](https://github.com/cu-e/nocterm/commit/b43791d444bed287325e10f06e096b7d1231dc95))
* **agent:** keep terminal tools working for Hermes and after rebuilds ([bbe95e1](https://github.com/cu-e/nocterm/commit/bbe95e1ff98e10b5ecc23c6d6d9b833a4dde8724))
* **agent:** keep terminal tools working for Hermes and after rebuilds ([5784459](https://github.com/cu-e/nocterm/commit/5784459ea008cd3799f2124fcd8c0d3424cb12ab))
* **agent:** persist bridge-owned tool outcomes ([9efd3af](https://github.com/cu-e/nocterm/commit/9efd3af4dd909adfe747aa48fea4bf2ab768fedd))
* **agent:** render tool row sections independently ([a73db59](https://github.com/cu-e/nocterm/commit/a73db5973462bd349ba37cdc8de1a1c9c26ae35a))
* **agent:** replace truncated previews with complete tool results ([9ddba71](https://github.com/cu-e/nocterm/commit/9ddba71133ed06e615c80277138adcfc9cddb522))
* **agent:** show rejected tool requests and Codex errors ([93e8566](https://github.com/cu-e/nocterm/commit/93e85664880c1dc5942a97aa479fc7a284e1f82c))
* **containers-ui:** bind destructive confirmation to its host ([fbdf7ae](https://github.com/cu-e/nocterm/commit/fbdf7aea0c01513a35d878b678700784685dffbe))
* **local:** cancel local commands and start them off the GUI thread ([8821134](https://github.com/cu-e/nocterm/commit/88211340d83793751d1e457a139dad87f7732be2))
* **monitor:** bound frame lines and deliver frames one at a time ([90975ad](https://github.com/cu-e/nocterm/commit/90975ad129e696a471132880d16ceb997c2048c3))
* **ui:** order layout and settings writes on quit ([f79adcd](https://github.com/cu-e/nocterm/commit/f79adcdd94bf06150f608f8b8c51b5af3fd107de))


### Documentation

* record architecture decisions and the layer rules ([4991b30](https://github.com/cu-e/nocterm/commit/4991b30f33aa7b9c939fd717b1ec21352eb0feb1))
* split the architecture notes into one document per layer ([e78d108](https://github.com/cu-e/nocterm/commit/e78d1084a61d0f2fd992ad5b1f216bbe773f6752))

## [3.0.0](https://github.com/cu-e/nocterm/compare/v2.0.0...v3.0.0) (2026-10-08)


### ⚠ BREAKING CHANGES

* **agent:** Linux AI agents require systemd 254 or newer and a running systemd user manager. Managed agent startup fails closed when this prerequisite is unavailable.

### Features

* **agent:** configure provider permission prompts ([0b446f1](https://github.com/cu-e/nocterm/commit/0b446f1c83ab85a24a8fb41c47818505923d7ec6))
* **agent:** persist composer drafts and add message navigation ([3195347](https://github.com/cu-e/nocterm/commit/31953473e7686adaa720934f2ebe58bdd8ebec38))


### Bug Fixes

* **acp:** classify missing rollout as unavailable restore error ([c2c102c](https://github.com/cu-e/nocterm/commit/c2c102c6f63b440bb1c1905e75058271e76ef839))
* **agent:** bound live resources independently of chat history ([bf4abcf](https://github.com/cu-e/nocterm/commit/bf4abcfc98993759c9d98abea4b4b04c9638d000))
* **agent:** dismiss usage card on escape and focus loss ([af8dd5b](https://github.com/cu-e/nocterm/commit/af8dd5b3ddc08f2291d088f656b39eba8a44ce9d))
* **agent:** render provider terminal calls and results ([12face9](https://github.com/cu-e/nocterm/commit/12face983be72e5c8d82608cf498d1d2822b842d))
* **terminal:** preserve interrupt key routing ([9d722cc](https://github.com/cu-e/nocterm/commit/9d722cca582eed2e35b8e28c1aba960a4d599b46))
* **terminal:** scroll selection beyond viewport edges ([04c4320](https://github.com/cu-e/nocterm/commit/04c4320262e9322cf6b12ef9b66c41c21f7866f2))
* **vt:** track pointer interaction state ([163a215](https://github.com/cu-e/nocterm/commit/163a2158870717b13fac3c98639edbdb0a21d59e))

## [2.0.0](https://github.com/cu-e/nocterm/compare/v1.5.0...v2.0.0) (2026-10-07)


### ⚠ BREAKING CHANGES

* **terminal:** run_command requires a known, empty shell prompt. Use exec_command on SSH sessions without shell integration.

### Features

* **agent:** execute scoped host commands ([e4cb88c](https://github.com/cu-e/nocterm/commit/e4cb88c342572438c48dd9bea3ba5ef145eb2d22))
* **files:** add editable paths with asynchronous completion ([3ec6e07](https://github.com/cu-e/nocterm/commit/3ec6e070ece90d4396a4b55f57e2f59915291bf6))
* **files:** merge explorer path interactions into dev ([9e45d43](https://github.com/cu-e/nocterm/commit/9e45d4388f21897a6f1b0b5c0e81dc5a7c9db6d3))
* **terminal:** improve terminal interaction ([9ac83ab](https://github.com/cu-e/nocterm/commit/9ac83ab96f18e588cc1d958be0a091fed4a3970c))
* **terminal:** paste dragged explorer paths into terminals ([e0239cb](https://github.com/cu-e/nocterm/commit/e0239cb5a74a769fcb234a7b99de6c7acc0adf73))
* **workspace:** add local terminal tabs with header controls ([f52a805](https://github.com/cu-e/nocterm/commit/f52a8057ed600e47162693ef0e5a1a74b35c1369))


### Bug Fixes

* **agent:** clarify terminal tool calls in chat ([c3a8b2c](https://github.com/cu-e/nocterm/commit/c3a8b2cd4a33b0f984a6f0af1e6f3c56673de649))
* **ai:** preserve credential masks across workspace aliases ([2e2ff10](https://github.com/cu-e/nocterm/commit/2e2ff10ee8c9d08f3ec661e3276824aa8b4b61aa))
* **device-unlock:** report fingerprint attempt state ([9d30482](https://github.com/cu-e/nocterm/commit/9d30482573fa1603fcdcc5eb82ccadff1743008f))
* **files:** refine explorer directory navigation ([f85bd77](https://github.com/cu-e/nocterm/commit/f85bd7708179f193f56efac5407392c87123be84))
* **ssh:** prevent blocked program startup ([9deef2f](https://github.com/cu-e/nocterm/commit/9deef2fa3ede529f2b3239932fc672c4d1843ec1))
* **terminal:** guard agent commands with prompt ownership ([2d270d5](https://github.com/cu-e/nocterm/commit/2d270d5dce08e08177b40ecb695a13c181b69bdd))
* **vault-broker:** persist fingerprint attempt limits ([586f659](https://github.com/cu-e/nocterm/commit/586f6595e0d113d9a28e35ef8b88c4babe49362a))
* **workspace:** keep zoomed terminal groups interactive ([ef78bbd](https://github.com/cu-e/nocterm/commit/ef78bbd73fc56980beae63b31a9f436ebe71894d))
* **workspace:** stop dock zoom event feedback ([77b3c05](https://github.com/cu-e/nocterm/commit/77b3c055c14ca32cdc8c03b3d39c104430e66f9b))
* **workspace:** unify terminal tab operations ([b9ef593](https://github.com/cu-e/nocterm/commit/b9ef593ea95f85f734528ccdd926b36a7118f049))


### Performance

* **terminal:** reuse unchanged terminal frames ([40a7a8a](https://github.com/cu-e/nocterm/commit/40a7a8a15c00b41a567aa081a56ca894b0d53cad))
* **ui:** add opt-in Linux retained rendering ([a8ab0aa](https://github.com/cu-e/nocterm/commit/a8ab0aa1d6094fbdc016270cdbe2e57c6051b8bc))
* **ui:** retain Windows renderer frames ([0b25b4b](https://github.com/cu-e/nocterm/commit/0b25b4b730e717cdcc02d3bc96b5c35890391549))


### Documentation

* **ui:** mark shared GPUI fork modifications ([a239938](https://github.com/cu-e/nocterm/commit/a2399389df228f604ea6cfc334ba7878c23f7d56))
* **ui:** mark the spring animation fork change ([2891ad4](https://github.com/cu-e/nocterm/commit/2891ad4eade0aba5e7017bf016737e276c0dc432))

## [1.5.0](https://github.com/cu-e/nocterm/compare/v1.4.2...v1.5.0) (2026-10-07)


### Features

* **agent:** render tool input and collapse titles ([c92bb61](https://github.com/cu-e/nocterm/commit/c92bb61b21e0477171e39201677fe6b6c2a82613))
* **agent:** render tool input and collapse titles ([5eaa820](https://github.com/cu-e/nocterm/commit/5eaa82085026e3f9c60f591be70ff881be123384))
* **snippets-ui:** organise attachments into a searchable tree ([b9b5c13](https://github.com/cu-e/nocterm/commit/b9b5c1381789462e60741554222f44d0a58bd068))
* **snippets-ui:** run snippets in the focused terminal ([df4a305](https://github.com/cu-e/nocterm/commit/df4a305bbbd21e8a56c3eb481eaf9a0db73d763a))
* **snippets:** add a contextual snippet library ([e678e6f](https://github.com/cu-e/nocterm/commit/e678e6fff8761718ec502e14c13beb7fcd7f24bf))
* **snippets:** add contextual snippet library ([440bf30](https://github.com/cu-e/nocterm/commit/440bf30293c3e0e3f798fb2b18b3a43e5c9fd125))
* **workspace:** show recent servers in the empty state ([721f3b9](https://github.com/cu-e/nocterm/commit/721f3b95a318e544a88e552427de0b49af0d217f))


### Bug Fixes

* **keymap:** expose snippet commands in the palette ([2a9145d](https://github.com/cu-e/nocterm/commit/2a9145d2e3ba267ff1fff2fc76cae8bb434504b4))
* **snippets-ui:** preserve modal ownership when saving ([b7ab9c8](https://github.com/cu-e/nocterm/commit/b7ab9c85b03ae07c9c3b13586d9aa1c3989050e4))
* **snippets-ui:** remove attachment labels from snippet rows ([9986c4c](https://github.com/cu-e/nocterm/commit/9986c4ca7e2e0d3416bc1466f5689088ac126a24))
* **ui:** preserve source appearance in drag previews ([c063ff3](https://github.com/cu-e/nocterm/commit/c063ff374688f74431ed945046a12ff4fe56508f))
* **vault-broker:** report failures and retry fingerprint verification ([ca2c3cc](https://github.com/cu-e/nocterm/commit/ca2c3cc95c68e3a102b52af67fce11c4c29c4815))
* **vault-broker:** report failures and retry fingerprint verification ([963f044](https://github.com/cu-e/nocterm/commit/963f044c6a5f46ecc33564937a94e6562660d213))
* **workspace:** place recent server icons before names ([0f9d7de](https://github.com/cu-e/nocterm/commit/0f9d7de30ed84c683f7767d5f2651853d56313a2))

## [1.4.2](https://github.com/cu-e/nocterm/compare/v1.4.1...v1.4.2) (2026-10-06)


### Bug Fixes

* keep license notices valid across release version bumps ([b655b61](https://github.com/cu-e/nocterm/commit/b655b61f6b22ca4d3e4a65e4ddad48616e390041))
* keep license notices valid across release version bumps ([4fd4c5b](https://github.com/cu-e/nocterm/commit/4fd4c5b5671ba77ec35495cfe4b484f3091844db))

## [1.4.1](https://github.com/cu-e/nocterm/compare/v1.4.0...v1.4.1) (2026-10-05)


### Bug Fixes

* **acp:** retry interrupted bridge reads and disconnect before cancel ([2a431f3](https://github.com/cu-e/nocterm/commit/2a431f3b92adae9f90729f1d98d3ea321107d879))

## [1.4.0](https://github.com/cu-e/nocterm/compare/v1.3.0...v1.4.0) (2026-10-05)


### Features

* **workspace:** add floating card layout with pill tabs ([ccf1f92](https://github.com/cu-e/nocterm/commit/ccf1f920e456ff15527817ae4b1223b44d92f5af))
* **workspace:** add floating card layout with pill tabs ([e165ca7](https://github.com/cu-e/nocterm/commit/e165ca714d71df34e2c58eec9851725b8603dfd7))


### Bug Fixes

* **workspace:** align floating tab bar with the agent header ([20013a2](https://github.com/cu-e/nocterm/commit/20013a27c3e9b603b8a694c1387e3b843780763d))
* **workspace:** keep card corner mask out of the scroll region ([1dee04f](https://github.com/cu-e/nocterm/commit/1dee04fcc4e086613285c291971fbe8a24ebbb37))

## [1.3.0](https://github.com/cu-e/nocterm/compare/v1.2.0...v1.3.0) (2026-10-05)


### Features

* **agent:** improve ACP commands, queued prompts and chat continuity ([02c34a2](https://github.com/cu-e/nocterm/commit/02c34a2166bfce75ed3b4e90d4087bf948639fc3))
* **agent:** improve ACP commands, queued prompts and chat continuity ([1fb4b00](https://github.com/cu-e/nocterm/commit/1fb4b004751c22c11e9361273c7236c264cacfb3))


### Performance

* batch terminal output events and cache idle workspace panels ([6d5c4cd](https://github.com/cu-e/nocterm/commit/6d5c4cd79fceee00a69129d8c09f796c46dda1f3))
* batch terminal output events and cache idle workspace panels ([a090ec0](https://github.com/cu-e/nocterm/commit/a090ec0aeab50e38a8d8812730d4f5fc7dd7ba7f))

## [1.2.0](https://github.com/cu-e/nocterm/compare/v1.1.0...v1.2.0) (2026-10-05)


### Features

* **connections:** reorder saved servers by drag and drop ([73a319b](https://github.com/cu-e/nocterm/commit/73a319b89748b9ac4c3eee2144eabecdd6490b10))
* **containers-ui:** add containers panel ([64c155e](https://github.com/cu-e/nocterm/commit/64c155eaa0743da471d7bd5e957757e57fc5f6b0))
* **files:** add an Explorer page to Settings ([7c017d2](https://github.com/cu-e/nocterm/commit/7c017d2aaf25c4227a9b8c50305dae23df2b857f))
* **files:** count remote folders and skip home and excluded folders ([4adefd9](https://github.com/cu-e/nocterm/commit/4adefd9cbcd41af3eb55a96e9baa32e6ae7296c6))
* **files:** open files with the chosen programs and in the file manager ([fc37d16](https://github.com/cu-e/nocterm/commit/fc37d16e70253bc0a6f29d38aa7aec30709a60f4))
* **files:** show transfer progress in Explorer and refresh when done ([afdec19](https://github.com/cu-e/nocterm/commit/afdec192259efec59cd0822547d2f9f214cb0486))
* **settings:** add explorer indexing and file opener settings ([a87481e](https://github.com/cu-e/nocterm/commit/a87481eb159a303d58ed4dafbc62ca6169eefeab))
* **workspace:** open a program on a connected host in a new tab ([5b72304](https://github.com/cu-e/nocterm/commit/5b72304c49213e0eb9305217a96b2407934bf6f9))


### Bug Fixes

* **connections:** keep a server in place when dropped on its own row ([3fc1835](https://github.com/cu-e/nocterm/commit/3fc183527a4defc36d76809b4e07ddc867d3c858))
* **files:** keep folder statistics and transfer refreshes consistent ([a9e13ff](https://github.com/cu-e/nocterm/commit/a9e13ffc2db9ba6ee1e888b85cfcc6b34588933e))
* **files:** name the folder that could not be listed ([b8160eb](https://github.com/cu-e/nocterm/commit/b8160eb453cdcf178d429656be47d080dee4245b))
* **local:** report the zsh working directory without a stray %25 ([0b51d2a](https://github.com/cu-e/nocterm/commit/0b51d2a7942b3e8dc24a6d753ca13f28420f8d09))
* **settings:** stop excluding common folder names from folder sizes ([929120a](https://github.com/cu-e/nocterm/commit/929120ac65787ccdbebd880b1ade014e229d1c99))
* **ssh:** make connection recovery actionable ([c3e585c](https://github.com/cu-e/nocterm/commit/c3e585c50e7f4c79dcf4c81ed7bd08602e79c994))
* **vault-ui:** submit the unlock password on Enter instead of closing ([b1bb434](https://github.com/cu-e/nocterm/commit/b1bb4346c2e630d7f4b8527095b6a53bc964cbec))
* **workspace:** open host programs from the active tab's sign-in ([243748a](https://github.com/cu-e/nocterm/commit/243748a23aee3c55d8b12caf8519cee4ab187e40))


### Documentation

* align release guidance with master ([2672496](https://github.com/cu-e/nocterm/commit/26724962dfe2f735db8804d12f9a0347c5b07d95))

## [1.1.0](https://github.com/cu-e/nocterm/compare/v1.0.0...v1.1.0) (2026-10-05)


### Features

* **monitor:** implement host resource monitoring and UI ([16defde](https://github.com/cu-e/nocterm/commit/16defde74d6eda78ec5c196881a4ef4f53b9ca1c))
* **monitor:** implement host resource monitoring and UI ([16defde](https://github.com/cu-e/nocterm/commit/16defde74d6eda78ec5c196881a4ef4f53b9ca1c))
* **monitor:** implement host resource monitoring and UI ([cc76b49](https://github.com/cu-e/nocterm/commit/cc76b498987da1b2a8296d2e12154cc5510079c2))


### Bug Fixes

* **app:** link the MSVC runtime statically and stop panicking on quit ([f17648b](https://github.com/cu-e/nocterm/commit/f17648bd4a601d0318b4ad1101e10d61fed93ac0))

## 1.0.0 (2026-10-04)


### ⚠ BREAKING CHANGES

* **app:** internal settings/profile mutation APIs and credential-association callbacks now return Tasks. Callers must await durable completion; settings drafts must retain their published revision.

### Features

* **acp:** add model selection and client tests ([bde561c](https://github.com/cu-e/nocterm/commit/bde561c5309e6bed6d8cc2e075ae35a6df8cf264))
* **agent:** add ACP chat panel and terminal context ([971088e](https://github.com/cu-e/nocterm/commit/971088ee523abef4422f51c003852554534973c2))
* **agent:** answer background sign-in prompts in the chat ([9a89124](https://github.com/cu-e/nocterm/commit/9a891242b84272f74c23830736d9880435340d04))
* **agent:** redesign the agent menu, history and approvals ([7d549ef](https://github.com/cu-e/nocterm/commit/7d549ef4164cac1d8331efd9e061725eb7f8bfee))
* **agent:** unlock the vault from the chat for background sign-in ([b20f5ab](https://github.com/cu-e/nocterm/commit/b20f5abec1e23e3446c8188983085809679364fa))
* **ai:** add usage, history and sandbox models ([d1dcfa2](https://github.com/cu-e/nocterm/commit/d1dcfa2b5e17e01cf559b506e80ee8d46ca86014))
* **app:** add titlebar menus and window actions ([4f1e18f](https://github.com/cu-e/nocterm/commit/4f1e18f7af230161ac1318c31a077d3c479cbab5))
* **app:** integrate operational notifications ([9b8d091](https://github.com/cu-e/nocterm/commit/9b8d091be2d6c3e15a67200cafdba95fec221a20))
* **app:** integrate packaging and vault chat unlock ([9b9de41](https://github.com/cu-e/nocterm/commit/9b9de41e38b3e4de9a92c44b9217ee1b88be485f))
* **app:** introduce extensible SSH workspace ([b86e26a](https://github.com/cu-e/nocterm/commit/b86e26afec378109d89e4a190cbb162ab3c883b2))
* **app:** wire keymap, agent auth and shortcut tests ([2d7250e](https://github.com/cu-e/nocterm/commit/2d7250ec18e849a003b7a5644e6ebb32290ab9c8))
* **connections:** move saved profiles between folders ([8034244](https://github.com/cu-e/nocterm/commit/80342445b52cb3da5c89ff213f76d240b5a11150))
* **connections:** organize connection editor sections ([7f9a884](https://github.com/cu-e/nocterm/commit/7f9a8843b01277d65a353b4a662910da2615e80d))
* **connections:** rename and delete groups from the sidebar ([e360f42](https://github.com/cu-e/nocterm/commit/e360f42dec23717a2790628c8274d994a71d9adf))
* **connections:** split the profile editor and add host facts ([61ea3b9](https://github.com/cu-e/nocterm/commit/61ea3b93532cd6101c4db440b699cbbe07be6c9f))
* **core:** add private runtime directory ([2a8e61f](https://github.com/cu-e/nocterm/commit/2a8e61f58b1242e70018d73ac5a778961598e950))
* **core:** extend paths and persistence helpers ([006115e](https://github.com/cu-e/nocterm/commit/006115e17a86f8cc8217c6992139ced74e415028))
* **design:** add tokens for the redesigned panels ([c3b6b57](https://github.com/cu-e/nocterm/commit/c3b6b5771e92b60fc83407205b86b23c2b18007f))
* **device-unlock:** activate the broker on demand and explain setup ([4fe436d](https://github.com/cu-e/nocterm/commit/4fe436dbdf11cc4d9bb1a671e8a223f5a411f76d))
* **files:** add contextual file management ([7ff699c](https://github.com/cu-e/nocterm/commit/7ff699c8bda375720c51983b20d944e8c6ea668c))
* **keymap:** extract key bindings into keymap and keymap-ui crates ([76ef017](https://github.com/cu-e/nocterm/commit/76ef0172250493f86c5e6438c047a6d22746f3a0))
* **session:** add remote file management contracts ([590ed6f](https://github.com/cu-e/nocterm/commit/590ed6fb6572e41195d59d0e67a2158cee9af363))
* **settings-ui:** host the vault in tabbed settings ([1ec53c9](https://github.com/cu-e/nocterm/commit/1ec53c9334a896d82630ef0dc6f01dbc548d6f0b))
* **settings-ui:** rebuild settings pages with shared fields ([d18f44b](https://github.com/cu-e/nocterm/commit/d18f44bcc1389409b31889de22679be2410287c7))
* **settings:** add ai settings schema ([16133ab](https://github.com/cu-e/nocterm/commit/16133abf95986e159a70b9e3236a5898fa0aa527))
* **settings:** extend the ai settings schema ([bb9515b](https://github.com/cu-e/nocterm/commit/bb9515ba83da7efeff98833f53280a7aabb3b48c))
* **terminal:** add search mode controls ([2ec9409](https://github.com/cu-e/nocterm/commit/2ec940995383cb2f8b59c805690b33708d8bcd4d))
* **terminal:** add searchable session command controls ([9b4bb24](https://github.com/cu-e/nocterm/commit/9b4bb249c6fca50f253330ffd5461813d93a0f73))
* **terminal:** extract secret prompts from the terminal view ([c32cb57](https://github.com/cu-e/nocterm/commit/c32cb5714fb076b06e2b9afbf151dd40e42caa14))
* **themes:** add selectable zed-compatible color themes ([67a1005](https://github.com/cu-e/nocterm/commit/67a10054c611372bd0aeec6776bb7d2671b06f10))
* **ui:** add form, layout and notice bar primitives ([f5de5e5](https://github.com/cu-e/nocterm/commit/f5de5e52e40d4b716463755b2550e196ed23c866))
* **ui:** add shared interaction components ([457c446](https://github.com/cu-e/nocterm/commit/457c44617d0770eb76fb9066f1a4e295fc8ea23b))
* **vault-broker:** keep fingerprint keys across Nocterm restarts ([e2df3cf](https://github.com/cu-e/nocterm/commit/e2df3cf4051569c7607ca1a9da1d3e53135e146b))
* **vault-ui:** split the vault page into view, render and unlock ([c0227a2](https://github.com/cu-e/nocterm/commit/c0227a214b253afac513f88354a85f012be2da9a))
* **vault-ui:** unlock with fingerprint from the unlock dialog ([4f1b7bf](https://github.com/cu-e/nocterm/commit/4f1b7bf045ab7f71a6ca35b570be4480f8aef174))
* **vault:** add authenticated device unlock providers ([68d0731](https://github.com/cu-e/nocterm/commit/68d07318d357dbcf18fc3956a45ca5ba6633c50c))
* **vault:** keep device unlock on until the user turns it off ([d07edb8](https://github.com/cu-e/nocterm/commit/d07edb8747c0ca0974807c669c2b7597e92e184b))
* **vault:** re-register session device unlock after password unlock ([41a3c10](https://github.com/cu-e/nocterm/commit/41a3c10c8f34601428dadad9583a141501897474))
* **vt:** add incremental Unicode terminal search ([9d1d158](https://github.com/cu-e/nocterm/commit/9d1d158220d984cd7765a10bb66b32fbf5edc9f7))
* **vt:** extract bounded terminal text ([8408915](https://github.com/cu-e/nocterm/commit/8408915b5588a619663a530a809eb2551eadb41f))
* **workspace:** add command palette and split workspace layout ([46bf06f](https://github.com/cu-e/nocterm/commit/46bf06ffc2a91f686e0340de8be7c3082445311d))
* **workspace:** add contextual tab controls ([a5b24e1](https://github.com/cu-e/nocterm/commit/a5b24e1d87d6c3788d587ce14e040f9aa41c54cb))
* **workspace:** route menus through focused item containers ([b71360f](https://github.com/cu-e/nocterm/commit/b71360f4385e526feb835bdcc9a4798e69655e6a))


### Bug Fixes

* **app:** harden audited service boundaries ([adb0c23](https://github.com/cu-e/nocterm/commit/adb0c23084b9f6c35335e9c2f27eefe8fab74878))
* **app:** name native workspace windows ([e70129e](https://github.com/cu-e/nocterm/commit/e70129e1dd030776d612bd6ed2a52084ca86f865))
* **connections:** preserve independent persistence errors ([1a4d7d3](https://github.com/cu-e/nocterm/commit/1a4d7d3b2cb1ecf159afdda4b2a83aa6ba150069))
* **connections:** replace stale editors when reloading ([1be2e96](https://github.com/cu-e/nocterm/commit/1be2e96ced4862d76f64dd0b9a74ea72a825e1a2))
* **settings-ui:** retain focus after menu dismissal ([655596b](https://github.com/cu-e/nocterm/commit/655596bd4222b78cf2ed4f2dbc1561bb1b577fc1))
* **transfers:** keep batch progress in creation order ([2f2fd0e](https://github.com/cu-e/nocterm/commit/2f2fd0eabb65f6023b6c229d33de1fb4359b4a9e))
* **ui:** composite imported terminal colors over component defaults ([5cfddaa](https://github.com/cu-e/nocterm/commit/5cfddaa63ab531fb8649c0a57d3a9bb038ae37e3))
* **vault-broker:** expire keys despite bus traffic ([d4c1916](https://github.com/cu-e/nocterm/commit/d4c191619059af2b7e2eccda5820aa400b37c811))
* **vault-broker:** reject stale verification completions ([af3bdf1](https://github.com/cu-e/nocterm/commit/af3bdf1866f976432d48b0f8242db8acc5eaa49c))
* **vault:** cancel outstanding native authentication ([9464935](https://github.com/cu-e/nocterm/commit/94649352af140af111806ba570cbe9271f6757c6))
* **vt:** bound retained terminal cell metadata ([0364316](https://github.com/cu-e/nocterm/commit/0364316f6b66dbc9291757ae65be5bf5faef5c9f))
* **workspace:** fully hide the local terminal dock ([5796185](https://github.com/cu-e/nocterm/commit/5796185fc68fd634acbdba1620fa3eac853bee8c))


### Documentation

* **app:** describe explorer and workspace controls ([0d216dd](https://github.com/cu-e/nocterm/commit/0d216dda4a366e98148c4d18be3a345af36d5cff))
* **app:** document menus and terminal search ([78829a0](https://github.com/cu-e/nocterm/commit/78829a0ec5822238e7b6fba0e08c87add592ef72))
* **app:** record architecture audit follow-up evidence ([159d9f9](https://github.com/cu-e/nocterm/commit/159d9f909b9245c30f605cc4bb00dfe1e5b19aa8))
* describe packaging and automatic fingerprint broker setup ([6c8b8f2](https://github.com/cu-e/nocterm/commit/6c8b8f262d7f19ed148dab987b8e3ac15b7fc61f))
* **ui:** describe interaction behavior and ownership ([1e84e15](https://github.com/cu-e/nocterm/commit/1e84e150a540cc96b4edecc7e2c2af6e792c024a))
* **vault-broker:** describe user-bound fingerprint keys ([15af5d3](https://github.com/cu-e/nocterm/commit/15af5d33538d2953ef30505c17a2eaa559262fc9))
