# What Rattle at 3237c14 does with the cases, by rattleify 0.4.0

Written by `tests/rules/check.py --write`. The cases are in `cases.toml`.

297 checks agree and 0 differ.

## Every check

| Rule | Case | Check | Rule says | Rattle | Agrees |
|---|---|---|---|---|---|
|  | `r000_clean` | plain build | builds | builds | yes |
|  | `r000_clean` | proved build | builds | builds | yes |
| R001 | `r001_proc_macro` | scan | reports it | reports it | yes |
| R001 | `r001_proc_macro` | plain build | refused | refused | yes |
| R007 | `r007_library_name` | scan | reports it | reports it | yes |
| R007 | `r007_library_name` | plain build | refused | refused | yes |
| R008 | `r008_edition` | scan | reports it | reports it | yes |
| R008 | `r008_edition` | plain build | builds | builds | yes |
| R008 | `r008_edition` | init build | builds | builds | yes |
| R008 | `r008_edition` | run (plain) | Without `crate_edition`, the order of 2024. | as the rule says | yes |
| R008 | `r008_edition` | run (init) | With `crate_edition = "2021"`, the order of 2021. | as the rule says | yes |
| R009 | `r009_features` | scan | reports it | reports it | yes |
| R009 | `r009_features` | plain build | refused | refused | yes |
| R009 | `r009_features` | init build | builds | builds | yes |
| R011 | `r011_root` | scan | reports it | reports it | yes |
| R011 | `r011_root` | plain build | refused | refused | yes |
| R011 | `r011_root` | init build | builds | builds | yes |
| R101 | `r101_static_mut` | scan | reports it | reports it | yes |
| R101 | `r101_static_mut` | plain build | refused | refused | yes |
| R102 | `r102_union` | scan | reports it | reports it | yes |
| R102 | `r102_union` | plain build | refused | refused | yes |
| R103 | `r103_packed` | scan | reports it | reports it | yes |
| R103 | `r103_packed` | plain build | refused | refused | yes |
| R104 | `r104_repr_c_enum` | scan | reports it | reports it | yes |
| R104 | `r104_repr_c_enum` | plain build | refused | refused | yes |
| R104 | `r104_repr_u8_enum` | scan | doesn't report it | doesn't report it | yes |
| R104 | `r104_repr_u8_enum` | plain build | builds | builds | yes |
| R105 | `r105_asm` | scan | reports it | reports it | yes |
| R105 | `r105_asm` | plain build | refused | refused | yes |
| R106 | `r106_core_arch` | scan | reports it | reports it | yes |
| R106 | `r106_core_arch` | plain build | refused | refused | yes |
| R107 | `r107_include_bytes` | scan | reports it | reports it | yes |
| R107 | `r107_include_bytes` | plain build | refused | refused | yes |
| R107 | `r107_include_str` | scan | doesn't report it | doesn't report it | yes |
| R107 | `r107_include_str` | plain build | builds | builds | yes |
| R108 | `r108_derive` | scan | reports it | reports it | yes |
| R108 | `r108_derive` | plain build | refused | refused | yes |
| R109 | `r109_attribute` | scan | reports it | reports it | yes |
| R109 | `r109_attribute` | plain build | refused | refused | yes |
| R110 | `r110_extern_system` | scan | reports it | reports it | yes |
| R110 | `r110_extern_system` | plain build | refused | refused | yes |
| R110 | `r110_extern_c` | scan | doesn't report it | doesn't report it | yes |
| R110 | `r110_extern_c` | plain build | builds | builds | yes |
| R111 | `r111_extern_static` | scan | reports it | reports it | yes |
| R111 | `r111_extern_static` | plain build | refused | refused | yes |
| R112 | `r112_link` | scan | reports it | reports it | yes |
| R112 | `r112_link` | plain build | refused | refused | yes |
| R113 | `r113_global_allocator` | scan | reports it | reports it | yes |
| R113 | `r113_global_allocator` | plain build | refused | refused | yes |
| R114 | `r114_read_volatile` | scan | reports it | reports it | yes |
| R114 | `r114_read_volatile` | plain build | refused | refused | yes |
| R115 | `r115_iterator_fold` | scan | reports it | reports it | yes |
| R115 | `r115_iterator_fold` | plain build | refused | refused | yes |
| R115 | `r115_iterator_size_hint` | scan | doesn't report it | doesn't report it | yes |
| R115 | `r115_iterator_size_hint` | plain build | builds | builds | yes |
| R115 | `r115_clone_from` | scan | reports it | reports it | yes |
| R115 | `r115_clone_from` | plain build | refused | refused | yes |
| R115 | `r115_partial_eq_ne` | scan | reports it | reports it | yes |
| R115 | `r115_partial_eq_ne` | plain build | refused | refused | yes |
| R115 | `r115_ord_max` | scan | reports it | reports it | yes |
| R115 | `r115_ord_max` | plain build | refused | refused | yes |
| R115 | `r115_write_fmt` | scan | reports it | reports it | yes |
| R115 | `r115_write_fmt` | plain build | refused | refused | yes |
| R115 | `r115_read_take` | scan | reports it | reports it | yes |
| R115 | `r115_read_take` | plain build | refused | refused | yes |
| R115 | `r115_not_final` | scan | doesn't report it | doesn't report it | yes |
| R115 | `r115_not_final` | plain build | builds | builds | yes |
| R115 | `r115_own_trait` | scan | doesn't report it | doesn't report it | yes |
| R115 | `r115_own_trait` | plain build | builds | builds | yes |
| R116 | `r116_expr_2021` | scan | reports it | reports it | yes |
| R116 | `r116_expr_2021` | plain build | refused | refused | yes |
| R116 | `r116_expr` | scan | doesn't report it | doesn't report it | yes |
| R116 | `r116_expr` | plain build | builds | builds | yes |
| R117 | `r117_raw_name` | scan | reports it | reports it | yes |
| R117 | `r117_raw_name` | plain build | refused | refused | yes |
| R117 | `r117_raw_keyword` | scan | doesn't report it | doesn't report it | yes |
| R117 | `r117_raw_keyword` | plain build | builds | builds | yes |
| R118 | `r118_impl_os_str` | scan | reports it | reports it | yes |
| R118 | `r118_impl_os_str` | plain build | refused | refused | yes |
| R118 | `r118_impl_path` | scan | reports it | reports it | yes |
| R118 | `r118_impl_path` | plain build | refused | refused | yes |
| R118 | `r118_impl_dyn` | scan | reports it | reports it | yes |
| R118 | `r118_impl_dyn` | plain build | refused | refused | yes |
| R118 | `r118_impl_box_dyn` | scan | doesn't report it | doesn't report it | yes |
| R118 | `r118_impl_box_dyn` | plain build | builds | builds | yes |
| R118 | `r118_impl_reference` | scan | doesn't report it | doesn't report it | yes |
| R118 | `r118_impl_reference` | plain build | builds | builds | yes |
| R119 | `r119_partial_eq_str` | scan | reports it | reports it | yes |
| R119 | `r119_partial_eq_str` | plain build | refused | refused | yes |
| R119 | `r119_borrow_path` | scan | reports it | reports it | yes |
| R119 | `r119_borrow_path` | plain build | refused | refused | yes |
| R119 | `r119_bound` | scan | reports it | reports it | yes |
| R119 | `r119_bound` | plain build | refused | refused | yes |
| R119 | `r119_bound_target` | scan | reports it | reports it | yes |
| R119 | `r119_bound_target` | plain build | refused | refused | yes |
| R119 | `r119_partial_eq_reference` | scan | doesn't report it | doesn't report it | yes |
| R119 | `r119_partial_eq_reference` | plain build | builds | builds | yes |
| R119 | `r119_conversions` | scan | doesn't report it | doesn't report it | yes |
| R119 | `r119_conversions` | plain build | builds | builds | yes |
| R120 | `r120_library_trait_for_str` | scan | reports it | reports it | yes |
| R120 | `r120_library_trait_for_str` | plain build | refused | refused | yes |
| R120 | `r120_associated_type` | scan | reports it | reports it | yes |
| R120 | `r120_associated_type` | plain build | refused | refused | yes |
| R120 | `r120_for_reference` | scan | doesn't report it | doesn't report it | yes |
| R120 | `r120_for_reference` | plain build | builds | builds | yes |
| R121 | `r121_box_os_str` | scan | reports it | reports it | yes |
| R121 | `r121_box_os_str` | plain build | refused | refused | yes |
| R121 | `r121_arc_c_str` | scan | reports it | reports it | yes |
| R121 | `r121_arc_c_str` | plain build | refused | refused | yes |
| R121 | `r121_other_pointers` | scan | doesn't report it | doesn't report it | yes |
| R121 | `r121_other_pointers` | plain build | builds | builds | yes |
| R122 | `r122_deref_os_str` | scan | reports it | reports it | yes |
| R122 | `r122_deref_os_str` | plain build | refused | refused | yes |
| R122 | `r122_deref_str` | scan | doesn't report it | doesn't report it | yes |
| R122 | `r122_deref_str` | plain build | builds | builds | yes |
| R123 | `r123_type_id` | scan | reports it | reports it | yes |
| R123 | `r123_type_id` | plain build | refused | refused | yes |
| R123 | `r123_type_name` | scan | reports it | reports it | yes |
| R123 | `r123_type_name` | plain build | refused | refused | yes |
| R123 | `r123_any` | scan | doesn't report it | doesn't report it | yes |
| R123 | `r123_any` | plain build | builds | builds | yes |
| R124 | `r124_own_type_of_str` | scan | reports it | reports it | yes |
| R124 | `r124_own_type_of_str` | plain build | refused | refused | yes |
| R124 | `r124_own_type_of_string` | scan | doesn't report it | doesn't report it | yes |
| R124 | `r124_own_type_of_string` | plain build | builds | builds | yes |
| R125 | `r125_const_of_parameter` | scan | reports it | reports it | yes |
| R125 | `r125_const_of_parameter` | plain build | refused | refused | yes |
| R125 | `r125_const_arithmetic` | scan | reports it | reports it | yes |
| R125 | `r125_const_arithmetic` | plain build | refused | refused | yes |
| R125 | `r125_const_none` | scan | reports it | reports it | yes |
| R125 | `r125_const_none` | plain build | refused | refused | yes |
| R125 | `r125_trait_default` | scan | reports it | reports it | yes |
| R125 | `r125_trait_default` | plain build | refused | refused | yes |
| R125 | `r125_const_block` | scan | reports it | reports it | yes |
| R125 | `r125_const_block` | plain build | refused | refused | yes |
| R125 | `r125_forward` | scan | doesn't report it | doesn't report it | yes |
| R125 | `r125_forward` | plain build | builds | builds | yes |
| R125 | `r125_function` | scan | doesn't report it | doesn't report it | yes |
| R125 | `r125_function` | plain build | builds | builds | yes |
| R126 | `r126_associated_slice` | scan | reports it | reports it | yes |
| R126 | `r126_associated_slice` | plain build | refused | refused | yes |
| R126 | `r126_index_str` | scan | reports it | reports it | yes |
| R126 | `r126_index_str` | plain build | refused | refused | yes |
| R126 | `r126_associated_dyn` | scan | reports it | reports it | yes |
| R126 | `r126_associated_dyn` | plain build | refused | refused | yes |
| R126 | `r126_deref_dyn` | scan | reports it | reports it | yes |
| R126 | `r126_deref_dyn` | plain build | refused | refused | yes |
| R126 | `r126_associated_path` | scan | reports it | reports it | yes |
| R126 | `r126_associated_path` | plain build | refused | refused | yes |
| R126 | `r126_alias` | scan | reports it | reports it | yes |
| R126 | `r126_alias` | plain build | refused | refused | yes |
| R126 | `r126_sized` | scan | doesn't report it | doesn't report it | yes |
| R126 | `r126_sized` | plain build | builds | builds | yes |
| R127 | `r127_number` | scan | reports it | reports it | yes |
| R127 | `r127_number` | plain build | refused | refused | yes |
| R127 | `r127_trait_default` | scan | reports it | reports it | yes |
| R127 | `r127_trait_default` | plain build | refused | refused | yes |
| R127 | `r127_from_bound` | scan | reports it | reports it | yes |
| R127 | `r127_from_bound` | plain build | refused | refused | yes |
| R127 | `r127_suffix` | scan | doesn't report it | doesn't report it | yes |
| R127 | `r127_suffix` | plain build | builds | builds | yes |
| R127 | `r127_nothing_suggests` | scan | doesn't report it | doesn't report it | yes |
| R127 | `r127_nothing_suggests` | plain build | builds | builds | yes |
| R201 | `r201_command` | scan | reports it | reports it | yes |
| R201 | `r201_command` | plain build | refused | refused | yes |
| R202 | `r202_set_var` | scan | reports it | reports it | yes |
| R202 | `r202_set_var` | plain build | refused | refused | yes |
| R202 | `r202_read_var` | scan | doesn't report it | doesn't report it | yes |
| R202 | `r202_read_var` | plain build | builds | builds | yes |
| R203 | `r203_wait_timeout` | scan | reports it | reports it | yes |
| R203 | `r203_wait_timeout` | plain build | builds | builds | yes |
| R203 | `r203_wait_timeout` | run (plain) | Nobody notifies, so the wait runs out. | as the rule says | yes |
| R203 | `r203_wait` | scan | doesn't report it | doesn't report it | yes |
| R203 | `r203_wait` | plain build | builds | builds | yes |
| R204 | `r204_new_cyclic` | scan | reports it | reports it | yes |
| R204 | `r204_new_cyclic` | plain build | refused | refused | yes |
| R205 | `r205_ref_map` | scan | reports it | reports it | yes |
| R205 | `r205_ref_map` | plain build | builds | builds | yes |
| R205 | `r205_ref_map_dyn` | scan | reports it | reports it | yes |
| R205 | `r205_ref_map_dyn` | plain build | refused | refused | yes |
| R205 | `r205_borrow_dyn` | scan | doesn't report it | doesn't report it | yes |
| R205 | `r205_borrow_dyn` | plain build | builds | builds | yes |
| R205 | `r205_borrow` | scan | doesn't report it | doesn't report it | yes |
| R205 | `r205_borrow` | plain build | builds | builds | yes |
| R206 | `r206_flatten` | scan | reports it | reports it | yes |
| R206 | `r206_flatten` | plain build | refused | refused | yes |
| R206 | `r206_flatten_unnamed` | scan | doesn't report it | doesn't report it | yes |
| R206 | `r206_flatten_unnamed` | plain build | builds | builds | yes |
| R207 | `r207_from_encoded_bytes` | scan | reports it | reports it | yes |
| R207 | `r207_from_encoded_bytes` | plain build | refused | refused | yes |
| R207 | `r207_into_boxed_os_str` | scan | reports it | reports it | yes |
| R207 | `r207_into_boxed_os_str` | plain build | refused | refused | yes |
| R207 | `r207_from_bytes` | scan | doesn't report it | doesn't report it | yes |
| R207 | `r207_from_bytes` | plain build | builds | builds | yes |
| R207 | `r207_from_bytes` | proved build | builds | builds | yes |
| R301 | `r301_catch_unwind` | scan | reports it | reports it | yes |
| R301 | `r301_catch_unwind` | plain build | builds | builds | yes |
| R301 | `r301_catch_unwind` | run (plain) | The panic kills the process, so nothing is caught. | as the rule says | yes |
| R302 | `r302_hash_seed` | scan | reports it | reports it | yes |
| R302 | `r302_hash_seed` | plain build | builds | builds | yes |
| R302 | `r302_hash_seed` | run (plain) | With a fixed seed, every run lists the keys in the same order. | as the rule says | yes |
| R303 | `r303_backtrace` | scan | reports it | reports it | yes |
| R303 | `r303_backtrace` | plain build | builds | builds | yes |
| R303 | `r303_backtrace` | run (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | scan | reports it | reports it | yes |
| R304 | `r304_panic_hook` | plain build | builds | builds | yes |
| R304 | `r304_panic_hook` | run macro (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run expect (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run result (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run any (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run index (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run option (plain) |  | as the rule says | yes |
| R304 | `r304_panic_hook` | run overflow (plain) |  | as the rule says | yes |
| R401 | `r401_unsafe` | scan | reports it | reports it | yes |
| R401 | `r401_unsafe` | init build | builds | builds | yes |
| R401 | `r401_unsafe` | proved build | refused | refused | yes |
| R401 | `r401_float_cast` | scan | doesn't report it | doesn't report it | yes |
| R401 | `r401_float_cast` | init build | builds | builds | yes |
| R401 | `r401_float_cast` | proved build | builds | builds | yes |
| R402 | `r402_foreign` | scan | reports it | reports it | yes |
| R402 | `r402_foreign` | init build | builds | builds | yes |
| R402 | `r402_foreign` | proved build | refused | refused | yes |
| R403 | `r403_export` | scan | reports it | reports it | yes |
| R403 | `r403_export` | init build | builds | builds | yes |
| R403 | `r403_export` | proved build | builds | builds | yes |
| R404 | `r404_iterator_count` | scan | reports it | reports it | yes |
| R404 | `r404_iterator_count` | init build | builds | builds | yes |
| R404 | `r404_iterator_count` | proved build | refused | refused | yes |
| R404 | `r404_iterator_plain` | scan | doesn't report it | doesn't report it | yes |
| R404 | `r404_iterator_plain` | proved build | builds | builds | yes |
| R404 | `r404_in_macro` | scan | reports it | reports it | yes |
| R404 | `r404_in_macro` | init build | builds | builds | yes |
| R404 | `r404_in_macro` | proved build | refused | refused | yes |
| R405 | `r405_downcast` | scan | reports it | reports it | yes |
| R405 | `r405_downcast` | init build | builds | builds | yes |
| R405 | `r405_downcast` | proved build | refused | refused | yes |
| R405 | `r405_downcast_library` | scan | reports it | reports it | yes |
| R405 | `r405_downcast_library` | init build | builds | builds | yes |
| R405 | `r405_downcast_library` | proved build | builds | builds | yes |
| R405 | `r405_downcast_ref` | scan | doesn't report it | doesn't report it | yes |
| R405 | `r405_downcast_ref` | proved build | builds | builds | yes |
| R406 | `r406_as_ref_path` | scan | reports it | reports it | yes |
| R406 | `r406_as_ref_path` | init build | builds | builds | yes |
| R406 | `r406_as_ref_path` | proved build | refused | refused | yes |
| R406 | `r406_path_new` | scan | doesn't report it | doesn't report it | yes |
| R406 | `r406_path_new` | proved build | builds | builds | yes |
| R407 | `r407_for_bound` | scan | reports it | reports it | yes |
| R407 | `r407_for_bound` | init build | builds | builds | yes |
| R407 | `r407_for_bound` | proved build | refused | refused | yes |
| R407 | `r407_plain_bounds` | scan | doesn't report it | doesn't report it | yes |
| R407 | `r407_plain_bounds` | init build | builds | builds | yes |
| R407 | `r407_plain_bounds` | proved build | builds | builds | yes |
| R501 | `r501_env` | scan | reports it | reports it | yes |
| R501 | `r501_env` | plain build | refused | refused | yes |
| R501 | `r501_env` | init build | builds | builds | yes |
| R502 | `r502_thread_local` | scan | reports it | reports it | yes |
| R502 | `r502_thread_local` | plain build | builds | builds | yes |
| R502 | `r502_thread_local` | bare build | refused | refused | yes |
| R502 | `r502_thread_local` | init build | builds | builds | yes |
| R502 | `r502_thread_local` | proved build | builds | builds | yes |
| R503 | `r503_static_call` | scan | reports it | reports it | yes |
| R503 | `r503_static_call` | plain build | builds | builds | yes |
| R503 | `r503_static_call` | bare build | refused | refused | yes |
| R503 | `r503_static_call` | init build | builds | builds | yes |
| R503 | `r503_static_call` | proved build | builds | builds | yes |
| R503 | `r503_item_in_const` | scan | doesn't report it | doesn't report it | yes |
| R503 | `r503_item_in_const` | plain build | builds | builds | yes |
| R601 | `r601_feature` | scan | reports it | reports it | yes |
| R601 | `r601_feature` | plain build | refused | refused | yes |
| R602 | `r602_impl_str` | scan | reports it | reports it | yes |
| R602 | `r602_impl_str` | plain build | builds | builds | yes |
| R607 | `r607_as_deref` | scan | reports it | reports it | yes |
| R607 | `r607_as_deref` | plain build | refused | refused | yes |
| R607 | `r607_as_deref_library` | scan | reports it | reports it | yes |
| R607 | `r607_as_deref_library` | plain build | builds | builds | yes |
| R607 | `r607_as_ref_map` | scan | doesn't report it | doesn't report it | yes |
| R607 | `r607_as_ref_map` | plain build | builds | builds | yes |
| R608 | `r608_borrow` | scan | reports it | reports it | yes |
| R608 | `r608_borrow` | plain build | refused | refused | yes |
| R608 | `r608_borrow_sized` | scan | reports it | reports it | yes |
| R608 | `r608_borrow_sized` | plain build | builds | builds | yes |
| R608 | `r608_held` | scan | reports it | reports it | yes |
| R608 | `r608_held` | plain build | refused | refused | yes |
| R608 | `r608_own_trait` | scan | reports it | reports it | yes |
| R608 | `r608_own_trait` | plain build | refused | refused | yes |
| R608 | `r608_just_borrowed` | scan | doesn't report it | doesn't report it | yes |
| R608 | `r608_just_borrowed` | plain build | builds | builds | yes |
| R609 | `r609_path` | scan | reports it | reports it | yes |
| R609 | `r609_path` | plain build | refused | refused | yes |
| R609 | `r609_path_sized` | scan | reports it | reports it | yes |
| R609 | `r609_path_sized` | plain build | builds | builds | yes |
| R609 | `r609_operator` | scan | doesn't report it | doesn't report it | yes |
| R609 | `r609_operator` | plain build | builds | builds | yes |
| R603 | `r603_no_std` | scan | reports it | reports it | yes |
| R603 | `r603_no_std` | plain build | builds | builds | yes |
| R604 | `r604_other_targets` | scan | reports it | reports it | yes |
| R604 | `r604_other_targets` | plain build | builds | builds | yes |

## Why Rattle refused

- `r001_proc_macro`, plain: `error: nothing named `proc_macro` is in scope`
- `r007_library_name`, plain: `@@rattle+//library/heap:heap and @@//plain/r007_library_name:heap.tests are both crates named `heap`, so rename one`
- `r009_features`, plain: `error: nothing named `speed` is in scope`
- `r011_root`, plain: `error: can't read plain/r011_root/src/lib.rt: No such file or directory (os error 2)`
- `r101_static_mut`, plain: `error: not supported yet: `static mut``
- `r102_union`, plain: `error: unions aren't supported yet`
- `r103_packed`, plain: `error: not supported yet: a `repr` other than a struct's `C`, `transparent` or `align`, or an enum's integer type of up to 64 bits`
- `r104_repr_c_enum`, plain: `error: not supported yet: a `repr` other than a struct's `C`, `transparent` or `align`, or an enum's integer type of up to 64 bits`
- `r105_asm`, plain: `error: nothing named `arch` is in scope`
- `r106_core_arch`, plain: `error: nothing named `arch` is in scope`
- `r107_include_bytes`, plain: `error: no macro named `include_bytes` is in scope`
- `r108_derive`, plain: `error: nothing named `serde` is in scope`
- `r109_attribute`, plain: `error: expected `]``
- `r110_extern_system`, plain: `error: not supported yet: an `extern fn` whose ABI isn't "C"`
- `r111_extern_static`, plain: `error: not supported yet: statics in `extern` blocks`
- `r112_link`, plain: `error: unknown attribute`
- `r113_global_allocator`, plain: `error: nothing named `GlobalAlloc` is in scope`
- `r114_read_volatile`, plain: `error: nothing named `read_volatile` is in scope`
- `r115_iterator_fold`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r115_clone_from`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r115_partial_eq_ne`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r115_ord_max`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r115_write_fmt`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r115_read_take`, plain: `error: delete this override: the trait's method is `final`, as is any provided one that is `async` or returns `impl Trait`. If another method of the impl calls it, as a `clone` may call `clone_from`, move its body into a function of its own`
- `r116_expr_2021`, plain: `error: these rules are malformed, or have an unsupported fragment`
- `r117_raw_name`, plain: `error: `r#` can't come before this word; it is for keywords such as `type``
- `r118_impl_os_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r118_impl_path`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r118_impl_dyn`, plain: `error: not supported yet: an impl of a trait for a `dyn`; write it for a pointer, such as `&dyn A` or `Box<dyn A>``
- `r119_partial_eq_str`, plain: `error: not supported yet: `str`, a slice or a `dyn` as an argument of this trait`
- `r119_borrow_path`, plain: `error: not supported yet: `str`, a slice or a `dyn` as an argument of this trait`
- `r119_bound`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r119_bound_target`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r120_library_trait_for_str`, plain: `error: not supported yet: an impl for `str` or a slice, of another crate's trait or with an associated type`
- `r120_associated_type`, plain: `error: not supported yet: an impl for `str` or a slice, of another crate's trait or with an associated type`
- `r121_box_os_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r121_arc_c_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r122_deref_os_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r123_type_id`, plain: `error: `T` doesn't implement `Any`, since `T` doesn't implement `Spelled``
- `r123_type_name`, plain: `error: `T` doesn't implement `Any`, since `T` doesn't implement `Spelled``
- `r124_own_type_of_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r125_const_of_parameter`, plain: `error: a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter (a `usize` in a trait's impl)`
- `r125_const_arithmetic`, plain: `error: a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter (a `usize` in a trait's impl)`
- `r125_const_none`, plain: `error: a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter (a `usize` in a trait's impl)`
- `r125_trait_default`, plain: `error: a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter (a `usize` in a trait's impl)`
- `r125_const_block`, plain: `error: a constant can't depend on a generic parameter, except to forward a bound's constant, or its impl's const parameter (a `usize` in a trait's impl)`
- `r126_associated_slice`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r126_index_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r126_associated_dyn`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r126_deref_dyn`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r126_associated_path`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r126_alias`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r127_number`, plain: `error: types that a generic bound suggests but doesn't force aren't supported yet`
- `r127_trait_default`, plain: `error: types that a generic bound suggests but doesn't force aren't supported yet`
- `r127_from_bound`, plain: `error: types that a generic bound suggests but doesn't force aren't supported yet`
- `r201_command`, plain: `error: nothing named `Command` is in scope`
- `r202_set_var`, plain: `error: nothing named `set_var` is in scope`
- `r204_new_cyclic`, plain: `error: this type or trait has no member `new_cyclic``
- `r205_ref_map_dyn`, plain: `error: this type or trait has no member `map``
- `r206_flatten`, plain: `error: these generic arguments don't fit`
- `r207_from_encoded_bytes`, plain: `error: this type or trait has no member `from_encoded_bytes_unchecked``
- `r207_into_boxed_os_str`, plain: `error: `OsString` has no method `into_boxed_os_str` in scope`
- `r401_unsafe`, proved: `error: no rule proves this statement: this makes or follows a raw pointer`
- `r402_foreign`, proved: `error: a proved function uses `r402_foreign::abs`, which is foreign and unsafe`
- `r404_iterator_count`, proved: `error: `impl-Iterator-for-Down-count` has goals that proofs/ doesn't answer`
- `r404_in_macro`, proved: `error: `impl-Iterator-for-Down-last` has goals that proofs/ doesn't answer`
- `r405_downcast`, proved: `error: the program needs `alloc::object::unproved::impl-Box-dyn-Any-Drop-b::downcast`, which is foreign or which its crate's theorem leaves out`
- `r406_as_ref_path`, proved: `error: this impl owes `AsPath`'s `text: Self → List ℕ`; export `impl-AsRef-std-path-Path-for-Name-text` from specs/Impls.antt, or from proofs/Impls.antt if it is only a proof. If a method's proof needs a contract on a helper or a closure, rename a .rs file to .rt`
- `r407_for_bound`, proved: `error: the compiler can't yet check this item's statement against its source`
- `r501_env`, plain: `error: the build gives no variable of this name, as with `--env``
- `r502_thread_local`, bare: `error: the codegen interfaces don't describe `std::thread::local_key::LocalKey`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r503_static_call`, bare: `error: the codegen interfaces don't describe `core::sync::atomic::plain::Atomic`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r601_feature`, plain: `error: unknown attribute`
- `r607_as_deref`, plain: `error: `&Name` doesn't implement `ToTarget<Target = &str>``
- `r608_borrow`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r608_held`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r608_own_trait`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r609_path`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
