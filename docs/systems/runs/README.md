# Measurements and earlier attempts

Return to the [handoff](../results.md) for interpretation. Files are named by the SHA-256 of their exact contents. Run this from the repository root to verify every recorded digest.

```sh
(cd docs/systems/runs && sha256sum --check SHA256SUMS)
```

Before the first combined commit the recorded Git head was the contract baseline. These are development runs on the working tree. The commit field identifies the base in that case. Different binaries, operating systems, compiler settings and partial caches must be compared separately. An exit of 1 records the original reader race. Exit 3 records the M resource stop. The CLI archive starting with `3522` predates the fixes. The selected local build starts with `4d98`.

CI files contain measured job times and normalized command observations from GitHub jobs. Jobs can fail before producing a command sample. A setup failure or an unavailable command does not imply zero cost. Timestamps are UTC. The first-job interval starts at allocation. Wall time includes waits for further jobs. End-to-end includes the initial queue and final workflow accounting. Allocations are the sum of per-job elapsed seconds before provider billing multipliers and rounding.

- [Build 635692c, existing dependencies, series 1](f9657a8a87543f26bff81fe6e0ddf01a329b583a3928d889c18c2e1e82e5f22f.json)
- [Build 635692c, existing dependencies, series 2](836f2020e77ed938abd8a618c0b7b110d05c955619a9fa9ea82c4585ff45dd06.json)
- [Build 635692c, existing dependencies, series 3](9aa6dfc6500aed9c5b2ac1bf9db75805e236cde93e90524860bb579916600da2.json)
- [Build 635692c, existing dependencies, series 4](9f4aafbe24d6b48f3ceab58bf9961789f8cb9a1632c41defd825b6174cfe37ac.json)
- [Build 635692c, existing dependencies, series 5](353482ae00747c028270476a7c47f6a3083bd39b9710adbea5478e5a7e301f07.json)
- [Build 988368d, clean, series 1](f558529acaf6b30d3e7b03a762e4eaba963ef64e4c60c1793c3423cec52608d6.json)
- [Build 988368d, clean, series 2](2297f3c97fff45be74e418721c4f892e35c8535dd97df2f0e02a0605c68544e7.json)
- [Build 988368d, clean, series 3](f467e1b3029db87c38f97f58b95e850aa6327ecdc2979f66f7950d50303cdd87.json)
- [Build ca66f3e, existing dependencies, series 1](f8073ad18aae4766c4e6c0ce3dc77e508c9e76ee1819fbc5b8ee0a449ddbe115.json)
- [Build d56cb02, clean, series 4](3fe20ca699407a70e1b794747174da866d198327cb0128fa9a547ea54d2f8ad6.json)
- [Build d56cb02, clean, series 5](8b284a0c3e9a78f1caf6e10745392525960293246a64b07576ee7e6ac47af0e4.json)
- [Build deec904, clean, series 1](864c2099fed9da768fc06501793b986df11cbff9843d2e80f6d1f08d867aca9b.json)
- [CI 50366540297 success](61c9d68bee2876f030732a2a2956fcbb73237b0e935035722f69457d131e2fbf.json)
- [CI 50369511637 failure](533031047feba695324d90547808ef290bfff7073aabf2fd9a1aeb2cdc7aea12.json)
- [CI 50370207371 failure](0c6c3083de4ee0aceb03d395987307f1ef7048859c4da520d8774cfef20052d1.json)
- [CI 50370890710 success](32cf5f82731d0c3c466ecbc90452e1043ba9c73879ac7eecc751887839170b60.json)
- [CI 50372979904 success](f89b396292a37349d605416f216ed317b9618f5102dbcb8d41cd22532827abad.json)
- [CI 50374165229 success](b0846779c653e8808a0ffe2208659691620220447cd3b0f1baf4061d192509b9.json)
- [Final CI archive and member hashes](9cbe541071e94697053a767c15dd4e921f110415c83a27a6ff452a869c1ddc40.json)
- [Final CI commands and exit codes for mac](b61c648e725de2796afe6e022592bddec8598fe5d05e5902e2b364b905049628.json)
- [Final CI commands and exit codes for rust](aa70bba1c3e00e07c092ef0a5e0d54531eed767548277e76e96bde2fb9759bf6.json)
- [Final CI commands and exit codes for services](31a96185b99da8917292deb40681c4bb1214710afdcf4cca5a0b3f9d33af225d.json)
- [Final CI commands and exit codes for web](daf44a49cc7ee739c91828dadfee95a243e578d2faa102972eacffba49853f5f.json)
- [Final CI concurrent writers and receipts](ce54213213eec7c9a9508ed6c63ee597808fc7c85fe11a126670dde5cb6e6b54.json)
- [Line tables d56cb02, clean, series 1](f8b804b835bf524abf0c2d1821c299d787d2d880216e6089992c288c56d2c3bd.json)
- [Linux formola archive 3522f50872](cc01dbacc763c17bd5b9430f571a865c1db1225bac9db5f2934badd80dcee54f.json)
- [Linux formola archive 4d98322ea9](8dcdd09ef49c747f0e4dd4933d8b5fecbe0ffb9330cf1cf32acf7fbfebbda8c7.json)
- [Linux formola-self-host archive 91682c924b](c8d623e0591781aa6128c75a4c4863dd9919acd0ee596fa17af4ef206fc5fdc6.json)
- [Measured 10 Mbit/s catch-up with 128 new bytes per edit](707f4bcad8ba743fff82481de87c585e008dbe3cd163f43c6e2cecb3d42e60af.json)
- [Measured 10 Mibit/s catch-up with 128 new bytes per edit](b48245183e8cde0bbad0d66d12149b55f6bad1aef8b19474c15dfffff0120bdb.json)
- [Offline Chromium return at two viewport widths](df15468d48e953baa9e042b4afc43e0f98ce07b5b6b2ef8b1362f7236b720c0d.json)
- [Resolved minimal dependency graphs](d918779a17ab02986b57903127d55903a8566aa582db40752f3633a420ed97bd.json)
- [Runtime with 100 issues and 100 warm launches, binary 1523dd2822](c602b68d7e83b26905178f48d6b6804768b5fb982527080048735e4fc9fbafce.json)
- [Runtime with 100 issues and 100 warm launches, binary 247de16aa9](b0711a0e19f05e788f426d135113c9d4486fa3c4b300353a3725ba769c4f68bc.json)
- [Runtime with 10000 issues and 5 warm launches, binary 1523dd2822](991039bfb5e5f2711791b47573fdafa36824c899f3f85cb7a12b802f46d56545.json)
- [Stress M, exit 3, 0 receipts verified](61aecae9ba98a0ab12a1674f241688f97889d7385e0000071bb7c73fd10cb3ab.json)
- [Stress S, exit 0, 32 receipts verified](a376a285a35450e4257f07fd86f80028b8b4bdb270cf9ba2b307be3da842d532.json)
- [Stress one, exit 0, 45 receipts verified](b17b598171977ee3ec9e54a28f18b9842643a77130d5d8431bac84d818518809.json)
- [Stress one, exit 0, 47 receipts verified](adf144383051f97ac40d09eb7881566b23ae2b861223e6e34a16cc93cbc306b2.json)
- [Stress one, exit 0, 48 receipts verified](d67b4922bbefd43b687f310e2397dc2b1301902395b3a09a0dd6eeef848e3eb3.json)
- [Stress one, exit 1, 0 receipts verified](128f7144435edd5cafcae50cd7e10a72416c619084c5e6ba48f2af2456b03988.json)
- [Web assets for embedding](45a61ee81bf9d2ac9273e5392734deae15207f6e762f0bd44664d8ef152bec87.json)
- [Web assets with synthetic document](11591956a616b9bda41f76363e0214a37df90ba407df8e8d94d5d993cc600469.json)
