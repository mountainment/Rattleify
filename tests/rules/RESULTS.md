# What Rattle at 3237c14 does with the cases, by rattleify 0.4.0

Written by `tests/rules/check.py --write`. The cases are in `cases.toml`.

532 checks agree and 0 differ.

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
| R106 | `r106_feature_test` | scan | reports it | reports it | yes |
| R106 | `r106_feature_test` | plain build | refused | refused | yes |
| R107 | `r107_include_bytes` | scan | reports it | reports it | yes |
| R107 | `r107_include_bytes` | plain build | refused | refused | yes |
| R107 | `r107_include` | scan | reports it | reports it | yes |
| R107 | `r107_include` | plain build | refused | refused | yes |
| R107 | `r107_include_str` | scan | doesn't report it | doesn't report it | yes |
| R107 | `r107_include_str` | plain build | builds | builds | yes |
| R108 | `r108_derive` | scan | reports it | reports it | yes |
| R108 | `r108_derive` | plain build | refused | refused | yes |
| R109 | `r109_attribute` | scan | reports it | reports it | yes |
| R109 | `r109_attribute` | plain build | refused | refused | yes |
| R110 | `r110_extern_system` | scan | reports it | reports it | yes |
| R110 | `r110_extern_system` | plain build | refused | refused | yes |
| R110 | `r110_no_abi` | scan | reports it | reports it | yes |
| R110 | `r110_no_abi` | plain build | refused | refused | yes |
| R110 | `r110_fn_type` | scan | reports it | reports it | yes |
| R110 | `r110_fn_type` | plain build | refused | refused | yes |
| R110 | `r110_block` | scan | reports it | reports it | yes |
| R110 | `r110_block` | plain build | refused | refused | yes |
| R110 | `r110_extern_c` | scan | doesn't report it | doesn't report it | yes |
| R110 | `r110_extern_c` | plain build | builds | builds | yes |
| R111 | `r111_extern_static` | scan | reports it | reports it | yes |
| R111 | `r111_extern_static` | plain build | refused | refused | yes |
| R112 | `r112_link` | scan | reports it | reports it | yes |
| R112 | `r112_link` | plain build | refused | refused | yes |
| R113 | `r113_global_allocator` | scan | reports it | reports it | yes |
| R113 | `r113_global_allocator` | plain build | refused | refused | yes |
| R113 | `r113_system` | scan | reports it | reports it | yes |
| R113 | `r113_system` | plain build | refused | refused | yes |
| R114 | `r114_read_volatile` | scan | reports it | reports it | yes |
| R114 | `r114_read_volatile` | plain build | refused | refused | yes |
| R114 | `r114_write_volatile` | scan | reports it | reports it | yes |
| R114 | `r114_write_volatile` | plain build | refused | refused | yes |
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
| R128 | `r128_pointer_to_slice` | scan | reports it | reports it | yes |
| R128 | `r128_pointer_to_slice` | plain build | refused | refused | yes |
| R128 | `r128_nonnull_dyn` | scan | reports it | reports it | yes |
| R128 | `r128_nonnull_dyn` | plain build | refused | refused | yes |
| R128 | `r128_phantom_slice` | scan | reports it | reports it | yes |
| R128 | `r128_phantom_slice` | plain build | refused | refused | yes |
| R128 | `r128_mutex_slice` | scan | reports it | reports it | yes |
| R128 | `r128_mutex_slice` | plain build | refused | refused | yes |
| R128 | `r128_ref_str` | scan | reports it | reports it | yes |
| R128 | `r128_ref_str` | plain build | refused | refused | yes |
| R128 | `r128_box_refcell_dyn` | scan | reports it | reports it | yes |
| R128 | `r128_box_refcell_dyn` | plain build | refused | refused | yes |
| R128 | `r128_mut_str` | scan | reports it | reports it | yes |
| R128 | `r128_mut_str` | plain build | refused | refused | yes |
| R128 | `r128_pin_box_slice` | scan | reports it | reports it | yes |
| R128 | `r128_pin_box_slice` | plain build | refused | refused | yes |
| R128 | `r128_sized` | scan | doesn't report it | doesn't report it | yes |
| R128 | `r128_sized` | plain build | builds | builds | yes |
| R129 | `r129_above_the_root` | scan | reports it | reports it | yes |
| R129 | `r129_above_the_root` | plain build | refused | refused | yes |
| R129 | `r129_out_and_in` | scan | reports it | reports it | yes |
| R129 | `r129_out_and_in` | plain build | refused | refused | yes |
| R129 | `r129_concat` | scan | reports it | reports it | yes |
| R129 | `r129_concat` | plain build | refused | refused | yes |
| R129 | `r129_from_a_macro` | scan | reports it | reports it | yes |
| R129 | `r129_from_a_macro` | plain build | refused | refused | yes |
| R129 | `r129_inside` | scan | doesn't report it | doesn't report it | yes |
| R129 | `r129_inside` | plain build | builds | builds | yes |
| R130 | `r130_number` | scan | reports it | reports it | yes |
| R130 | `r130_number` | plain build | refused | refused | yes |
| R130 | `r130_pointer` | scan | reports it | reports it | yes |
| R130 | `r130_pointer` | plain build | refused | refused | yes |
| R130 | `r130_variable` | scan | reports it | reports it | yes |
| R130 | `r130_variable` | plain build | refused | refused | yes |
| R130 | `r130_fn_type` | scan | doesn't report it | doesn't report it | yes |
| R130 | `r130_fn_type` | plain build | builds | builds | yes |
| R131 | `r131_null` | scan | reports it | reports it | yes |
| R131 | `r131_null` | plain build | refused | refused | yes |
| R131 | `r131_typed` | scan | doesn't report it | doesn't report it | yes |
| R131 | `r131_typed` | plain build | builds | builds | yes |
| R132 | `r132_arc` | scan | reports it | reports it | yes |
| R132 | `r132_arc` | plain build | refused | refused | yes |
| R132 | `r132_trait_with_a_parameter` | scan | reports it | reports it | yes |
| R132 | `r132_trait_with_a_parameter` | plain build | refused | refused | yes |
| R132 | `r132_one_type` | scan | doesn't report it | doesn't report it | yes |
| R132 | `r132_one_type` | plain build | builds | builds | yes |
| R133 | `r133_new_unchecked` | scan | reports it | reports it | yes |
| R133 | `r133_new_unchecked` | plain build | refused | refused | yes |
| R133 | `r133_get_unchecked_mut` | scan | reports it | reports it | yes |
| R133 | `r133_get_unchecked_mut` | plain build | refused | refused | yes |
| R133 | `r133_map_unchecked_mut` | scan | reports it | reports it | yes |
| R133 | `r133_map_unchecked_mut` | plain build | refused | refused | yes |
| R133 | `r133_path` | scan | reports it | reports it | yes |
| R133 | `r133_path` | plain build | refused | refused | yes |
| R133 | `r133_as_pin_mut` | scan | reports it | reports it | yes |
| R133 | `r133_as_pin_mut` | plain build | refused | refused | yes |
| R133 | `r133_arc` | scan | reports it | reports it | yes |
| R133 | `r133_arc` | plain build | refused | refused | yes |
| R133 | `r133_safe` | scan | doesn't report it | doesn't report it | yes |
| R133 | `r133_safe` | plain build | builds | builds | yes |
| R134 | `r134_local_use` | scan | reports it | reports it | yes |
| R134 | `r134_local_use` | plain build | refused | refused | yes |
| R134 | `r134_whole_path` | scan | doesn't report it | doesn't report it | yes |
| R134 | `r134_whole_path` | init build | builds | builds | yes |
| R134 | `r134_whole_path` | proved build | builds | builds | yes |
| R135 | `r135_self` | scan | reports it | reports it | yes |
| R135 | `r135_self` | plain build | refused | refused | yes |
| R135 | `r135_projection` | scan | reports it | reports it | yes |
| R135 | `r135_projection` | plain build | refused | refused | yes |
| R135 | `r135_written_out` | scan | doesn't report it | doesn't report it | yes |
| R135 | `r135_written_out` | init build | builds | builds | yes |
| R135 | `r135_written_out` | proved build | builds | builds | yes |
| R136 | `r136_u128` | scan | reports it | reports it | yes |
| R136 | `r136_u128` | plain build | refused | refused | yes |
| R136 | `r136_u64` | scan | doesn't report it | doesn't report it | yes |
| R136 | `r136_u64` | init build | builds | builds | yes |
| R136 | `r136_u64` | proved build | builds | builds | yes |
| R201 | `r201_command` | scan | reports it | reports it | yes |
| R201 | `r201_command` | plain build | refused | refused | yes |
| R201 | `r201_stdio` | scan | reports it | reports it | yes |
| R201 | `r201_stdio` | plain build | refused | refused | yes |
| R201 | `r201_unix` | scan | reports it | reports it | yes |
| R201 | `r201_unix` | plain build | refused | refused | yes |
| R201 | `r201_exit` | scan | doesn't report it | doesn't report it | yes |
| R201 | `r201_exit` | plain build | builds | builds | yes |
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
| R204 | `r204_strong_count` | scan | reports it | reports it | yes |
| R204 | `r204_strong_count` | plain build | refused | refused | yes |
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
| R208 | `r208_slice_from_raw_parts` | scan | reports it | reports it | yes |
| R208 | `r208_slice_from_raw_parts` | plain build | refused | refused | yes |
| R208 | `r208_async_fn` | scan | reports it | reports it | yes |
| R208 | `r208_async_fn` | plain build | refused | refused | yes |
| R208 | `r208_panic_info` | scan | reports it | reports it | yes |
| R208 | `r208_panic_info` | plain build | refused | refused | yes |
| R208 | `r208_sleep_ms` | scan | reports it | reports it | yes |
| R208 | `r208_sleep_ms` | plain build | refused | refused | yes |
| R208 | `r208_atomic_init` | scan | reports it | reports it | yes |
| R208 | `r208_atomic_init` | plain build | refused | refused | yes |
| R208 | `r208_assert_matches` | scan | reports it | reports it | yes |
| R208 | `r208_assert_matches` | plain build | refused | refused | yes |
| R208 | `r208_there` | scan | doesn't report it | doesn't report it | yes |
| R208 | `r208_there` | plain build | builds | builds | yes |
| R209 | `r209_trim_left` | scan | reports it | reports it | yes |
| R209 | `r209_trim_left` | plain build | refused | refused | yes |
| R209 | `r209_compare_and_swap` | scan | reports it | reports it | yes |
| R209 | `r209_compare_and_swap` | plain build | refused | refused | yes |
| R209 | `r209_last_os_error` | scan | reports it | reports it | yes |
| R209 | `r209_last_os_error` | plain build | refused | refused | yes |
| R209 | `r209_leak` | scan | reports it | reports it | yes |
| R209 | `r209_leak` | plain build | refused | refused | yes |
| R209 | `r209_as_ptr_path` | scan | reports it | reports it | yes |
| R209 | `r209_as_ptr_path` | plain build | refused | refused | yes |
| R209 | `r209_new_uninit` | scan | reports it | reports it | yes |
| R209 | `r209_new_uninit` | plain build | refused | refused | yes |
| R209 | `r209_rem_euclid` | scan | reports it | reports it | yes |
| R209 | `r209_rem_euclid` | plain build | refused | refused | yes |
| R209 | `r209_there` | scan | doesn't report it | doesn't report it | yes |
| R209 | `r209_there` | plain build | builds | builds | yes |
| R210 | `r210_once_lock` | scan | reports it | reports it | yes |
| R210 | `r210_once_lock` | plain build | refused | refused | yes |
| R210 | `r210_poll` | scan | reports it | reports it | yes |
| R210 | `r210_poll` | plain build | refused | refused | yes |
| R210 | `r210_by_hand` | scan | doesn't report it | doesn't report it | yes |
| R210 | `r210_by_hand` | init build | builds | builds | yes |
| R210 | `r210_by_hand` | proved build | builds | builds | yes |
| R211 | `r211_char` | scan | reports it | reports it | yes |
| R211 | `r211_char` | plain build | refused | refused | yes |
| R211 | `r211_own_type` | scan | reports it | reports it | yes |
| R211 | `r211_own_type` | plain build | refused | refused | yes |
| R211 | `r211_library_type` | scan | reports it | reports it | yes |
| R211 | `r211_library_type` | plain build | refused | refused | yes |
| R211 | `r211_from` | scan | doesn't report it | doesn't report it | yes |
| R211 | `r211_from` | init build | builds | builds | yes |
| R211 | `r211_from` | proved build | builds | builds | yes |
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
| R408 | `r408_circle` | scan | reports it | reports it | yes |
| R408 | `r408_circle` | init build | builds | builds | yes |
| R408 | `r408_circle` | proved build | refused | refused | yes |
| R408 | `r408_function` | scan | reports it | reports it | yes |
| R408 | `r408_function` | init build | builds | builds | yes |
| R408 | `r408_function` | proved build | refused | refused | yes |
| R408 | `r408_own_trait` | scan | doesn't report it | doesn't report it | yes |
| R408 | `r408_own_trait` | init build | builds | builds | yes |
| R408 | `r408_own_trait` | proved build | builds | builds | yes |
| R409 | `r409_cell` | scan | reports it | reports it | yes |
| R409 | `r409_cell` | init build | builds | builds | yes |
| R409 | `r409_cell` | proved build | refused | refused | yes |
| R409 | `r409_library_types` | scan | doesn't report it | doesn't report it | yes |
| R409 | `r409_library_types` | init build | builds | builds | yes |
| R409 | `r409_library_types` | proved build | builds | builds | yes |
| R410 | `r410_pointer` | scan | reports it | reports it | yes |
| R410 | `r410_pointer` | init build | builds | builds | yes |
| R410 | `r410_pointer` | proved build | refused | refused | yes |
| R410 | `r410_uninit` | scan | reports it | reports it | yes |
| R410 | `r410_uninit` | init build | builds | builds | yes |
| R410 | `r410_uninit` | proved build | refused | refused | yes |
| R410 | `r410_function` | scan | doesn't report it | doesn't report it | yes |
| R410 | `r410_function` | init build | builds | builds | yes |
| R410 | `r410_function` | proved build | builds | builds | yes |
| R411 | `r411_addr_of` | scan | reports it | reports it | yes |
| R411 | `r411_addr_of` | init build | builds | builds | yes |
| R411 | `r411_addr_of` | proved build | refused | refused | yes |
| R411 | `r411_raw_borrow` | scan | reports it | reports it | yes |
| R411 | `r411_raw_borrow` | init build | builds | builds | yes |
| R411 | `r411_raw_borrow` | proved build | refused | refused | yes |
| R411 | `r411_exclusive` | scan | reports it | reports it | yes |
| R411 | `r411_exclusive` | init build | builds | builds | yes |
| R411 | `r411_exclusive` | proved build | refused | refused | yes |
| R411 | `r411_number` | scan | reports it | reports it | yes |
| R411 | `r411_number` | init build | builds | builds | yes |
| R411 | `r411_number` | proved build | refused | refused | yes |
| R411 | `r411_proved` | scan | doesn't report it | doesn't report it | yes |
| R411 | `r411_proved` | init build | builds | builds | yes |
| R411 | `r411_proved` | proved build | builds | builds | yes |
| R412 | `r412_file` | scan | reports it | reports it | yes |
| R412 | `r412_file` | init build | builds | builds | yes |
| R412 | `r412_file` | proved build | refused | refused | yes |
| R412 | `r412_boxed` | scan | reports it | reports it | yes |
| R412 | `r412_boxed` | init build | builds | builds | yes |
| R412 | `r412_boxed` | proved build | refused | refused | yes |
| R412 | `r412_function` | scan | reports it | reports it | yes |
| R412 | `r412_function` | init build | builds | builds | yes |
| R412 | `r412_function` | proved build | refused | refused | yes |
| R412 | `r412_in_a_struct` | scan | doesn't report it | doesn't report it | yes |
| R412 | `r412_in_a_struct` | init build | builds | builds | yes |
| R412 | `r412_in_a_struct` | proved build | builds | builds | yes |
| R413 | `r413_vec` | scan | reports it | reports it | yes |
| R413 | `r413_vec` | init build | builds | builds | yes |
| R413 | `r413_vec` | proved build | refused | refused | yes |
| R413 | `r413_named` | scan | reports it | reports it | yes |
| R413 | `r413_named` | init build | builds | builds | yes |
| R413 | `r413_named` | proved build | refused | refused | yes |
| R413 | `r413_from_fn` | scan | doesn't report it | doesn't report it | yes |
| R413 | `r413_from_fn` | init build | builds | builds | yes |
| R413 | `r413_from_fn` | proved build | builds | builds | yes |
| R414 | `r414_field` | scan | reports it | reports it | yes |
| R414 | `r414_field` | init build | builds | builds | yes |
| R414 | `r414_field` | proved build | refused | refused | yes |
| R414 | `r414_closure` | scan | reports it | reports it | yes |
| R414 | `r414_closure` | init build | builds | builds | yes |
| R414 | `r414_closure` | proved build | refused | refused | yes |
| R414 | `r414_generic` | scan | doesn't report it | doesn't report it | yes |
| R414 | `r414_generic` | init build | builds | builds | yes |
| R414 | `r414_generic` | proved build | builds | builds | yes |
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
| R503 | `r503_table` | scan | reports it | reports it | yes |
| R503 | `r503_table` | plain build | builds | builds | yes |
| R503 | `r503_table` | bare build | refused | refused | yes |
| R503 | `r503_table` | init build | builds | builds | yes |
| R503 | `r503_table` | proved build | builds | builds | yes |
| R503 | `r503_plain_table` | scan | doesn't report it | doesn't report it | yes |
| R503 | `r503_plain_table` | plain build | builds | builds | yes |
| R503 | `r503_plain_table` | bare build | builds | builds | yes |
| R503 | `r503_plain_table` | proved build | builds | builds | yes |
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
| R610 | `r610_to_owned` | scan | reports it | reports it | yes |
| R610 | `r610_to_owned` | plain build | refused | refused | yes |
| R610 | `r610_deref` | scan | reports it | reports it | yes |
| R610 | `r610_deref` | plain build | refused | refused | yes |
| R610 | `r610_sized` | scan | reports it | reports it | yes |
| R610 | `r610_sized` | plain build | builds | builds | yes |
| R610 | `r610_closure` | scan | doesn't report it | doesn't report it | yes |
| R610 | `r610_closure` | plain build | builds | builds | yes |
| R611 | `r611_field` | scan | reports it | reports it | yes |
| R611 | `r611_field` | plain build | refused | refused | yes |
| R611 | `r611_from` | scan | doesn't report it | doesn't report it | yes |
| R611 | `r611_from` | plain build | builds | builds | yes |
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
- `r106_feature_test`, plain: `error: no macro named `is_x86_feature_detected` is in scope`
- `r107_include_bytes`, plain: `error: no macro named `include_bytes` is in scope`
- `r107_include`, plain: `error: no macro named `include` is in scope`
- `r108_derive`, plain: `error: nothing named `serde` is in scope`
- `r109_attribute`, plain: `error: expected `]``
- `r110_extern_system`, plain: `error: not supported yet: an `extern fn` whose ABI isn't "C"`
- `r110_no_abi`, plain: `error: expected a string`
- `r110_fn_type`, plain: `error: not supported yet: an `extern fn` whose ABI isn't "C"`
- `r110_block`, plain: `error: not supported yet: ABIs other than "C", "Rattle" and "Rust"`
- `r111_extern_static`, plain: `error: not supported yet: statics in `extern` blocks`
- `r112_link`, plain: `error: unknown attribute`
- `r113_global_allocator`, plain: `error: nothing named `GlobalAlloc` is in scope`
- `r113_system`, plain: `error: nothing named `System` is in scope`
- `r114_read_volatile`, plain: `error: nothing named `read_volatile` is in scope`
- `r114_write_volatile`, plain: `error: `*mut u32` has no method `write_volatile` in scope`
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
- `r128_pointer_to_slice`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_nonnull_dyn`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_phantom_slice`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_mutex_slice`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_ref_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_box_refcell_dyn`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_mut_str`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r128_pin_box_slice`, plain: `error: no bound in scope and no impl shows what this type needs`
- `r129_above_the_root`, plain: `error: `include_str!` needs a UTF-8 file inside the folder of the crate's root, and can't get its path from a macro`
- `r129_out_and_in`, plain: `error: `include_str!` needs a UTF-8 file inside the folder of the crate's root, and can't get its path from a macro`
- `r129_concat`, plain: `error: `include_str!` needs a UTF-8 file inside the folder of the crate's root, and can't get its path from a macro`
- `r129_from_a_macro`, plain: `error: `include_str!` needs a UTF-8 file inside the folder of the crate's root, and can't get its path from a macro`
- `r130_number`, plain: `error: expected `usize`, found `{closure}``
- `r130_pointer`, plain: `error: expected `*const ()`, found `fn() -> ()``
- `r130_variable`, plain: `error: expected `usize`, found `{closure}``
- `r131_null`, plain: `error: this needs a type annotation`
- `r132_arc`, plain: `error: this impl applies to some of the same types as `r132_arc::impl-Handler-for-F``
- `r132_trait_with_a_parameter`, plain: `error: this impl applies to some of the same types as `r132_trait_with_a_parameter::impl-Handler-A-for-F``
- `r133_new_unchecked`, plain: `error: this type or trait has no member `new_unchecked``
- `r133_get_unchecked_mut`, plain: `error: calls of this method on a pinned pointer aren't supported yet`
- `r133_map_unchecked_mut`, plain: `error: calls of this method on a pinned pointer aren't supported yet`
- `r133_path`, plain: `error: this type or trait has no member `set``
- `r133_as_pin_mut`, plain: `error: `&pin mut Option<u32>` has no method `as_pin_mut` in scope`
- `r133_arc`, plain: `error: no bound in scope and no impl shows what this type needs`
- `r134_local_use`, plain: `error: nothing named `Cell` is in scope`
- `r135_self`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r135_projection`, plain: `error: this has no size, so it has to be behind a reference, or in a type such as `Box``
- `r136_u128`, plain: `error: not supported yet: const parameters other than `bool`, `char` and integers of up to 64 bits`
- `r201_command`, plain: `error: nothing named `Command` is in scope`
- `r201_stdio`, plain: `error: nothing named `Stdio` is in scope`
- `r201_unix`, plain: `error: nothing named `process` is in scope`
- `r202_set_var`, plain: `error: nothing named `set_var` is in scope`
- `r204_new_cyclic`, plain: `error: this type or trait has no member `new_cyclic``
- `r204_strong_count`, plain: `error: this type or trait has no member `decrement_strong_count``
- `r205_ref_map_dyn`, plain: `error: this type or trait has no member `map``
- `r206_flatten`, plain: `error: these generic arguments don't fit`
- `r207_from_encoded_bytes`, plain: `error: this type or trait has no member `from_encoded_bytes_unchecked``
- `r207_into_boxed_os_str`, plain: `error: `OsString` has no method `into_boxed_os_str` in scope`
- `r208_slice_from_raw_parts`, plain: `error: nothing named `slice_from_raw_parts` is in scope`
- `r208_async_fn`, plain: `error: nothing named `AsyncFn` is in scope`
- `r208_panic_info`, plain: `error: nothing named `PanicInfo` is in scope`
- `r208_sleep_ms`, plain: `error: nothing named `sleep_ms` is in scope`
- `r208_atomic_init`, plain: `error: nothing named `ATOMIC_USIZE_INIT` is in scope`
- `r208_assert_matches`, plain: `error: no macro named `assert_matches` is in scope`
- `r209_trim_left`, plain: `error: `&str` has no method `trim_left` in scope`
- `r209_compare_and_swap`, plain: `error: `&Atomic<u32>` has no method `compare_and_swap` in scope`
- `r209_last_os_error`, plain: `error: this type or trait has no member `last_os_error``
- `r209_leak`, plain: `error: this type or trait has no member `leak``
- `r209_as_ptr_path`, plain: `error: this type or trait has no member `as_ptr``
- `r209_new_uninit`, plain: `error: this type or trait has no member `new_uninit``
- `r209_rem_euclid`, plain: `error: `i32` has no method `wrapping_rem_euclid` in scope`
- `r210_once_lock`, plain: `error: the field `value` of `Cached` doesn't implement `LooseEq``
- `r210_poll`, plain: `error: the field `0` of `Asked` doesn't implement `LooseHash``
- `r211_char`, plain: `error: `char` doesn't implement `TryFrom<u8>``
- `r211_own_type`, plain: `error: this type or trait has no member `try_from``
- `r211_library_type`, plain: `error: this type or trait has no member `try_from``
- `r401_unsafe`, proved: `error: no rule proves this statement: this makes or follows a raw pointer`
- `r402_foreign`, proved: `error: a proved function uses `r402_foreign::abs`, which is foreign and unsafe`
- `r404_iterator_count`, proved: `error: `impl-Iterator-for-Down-count` has goals that proofs/ doesn't answer`
- `r404_in_macro`, proved: `error: `impl-Iterator-for-Down-last` has goals that proofs/ doesn't answer`
- `r405_downcast`, proved: `error: the program needs `alloc::object::unproved::impl-Box-dyn-Any-Drop-b::downcast`, which is foreign or which its crate's theorem leaves out`
- `r406_as_ref_path`, proved: `error: this impl owes `AsPath`'s `text: Self → List ℕ`; export `impl-AsRef-std-path-Path-for-Name-text` from specs/Impls.antt, or from proofs/Impls.antt if it is only a proof. If a method's proof needs a contract on a helper or a closure, rename a .rs file to .rt`
- `r407_for_bound`, proved: `error: the compiler can't yet check this item's statement against its source`
- `r408_circle`, proved: `error: no proof can be generated yet for a generic method that needs one of its own bound's generic methods, which leads back to it`
- `r408_function`, proved: `error: no proof can be generated yet for a generic method that needs one of its own bound's generic methods, which leads back to it`
- `r409_cell`, proved: `error: no proof can be generated yet for this static's first value, which is too large or holds a pointer to data, another crate's hidden type that isn't at its `first_value`, or a type with an `impl Owns` and no `first_values`; describe it as `SLOT` in Invariants.antt`
- `r410_pointer`, proved: `error: no proof can be generated yet for a constant or a static with another crate's hidden type, a cell, a raw pointer or a `dyn` in it`
- `r410_uninit`, proved: `error: no proof can be generated yet for a constant or a static with another crate's hidden type, a cell, a raw pointer or a `dyn` in it`
- `r411_addr_of`, proved: `error: no rule proves this statement: this makes or follows a raw pointer`
- `r411_raw_borrow`, proved: `error: no rule proves this statement: this makes or follows a raw pointer`
- `r411_exclusive`, proved: `error: no rule proves this statement: this makes or follows a raw pointer`
- `r411_number`, proved: `error: no proof can be generated yet for a cast from a number to a pointer, or of a function pointer`
- `r412_file`, proved: `error: can't state what this thread local holds: a type here has ghost parameters, and nothing says what they are`
- `r412_boxed`, proved: `error: `impl-HOOKS-LocalKey-access` has goals that proofs/ doesn't answer`
- `r412_function`, proved: `error: no proof can be generated yet for a thread local whose type has a function pointer, a `dyn` or ghost parameters; a pointer or a `dyn` can go in a struct's field`
- `r413_vec`, proved: `error: the codegen interfaces don't describe `alloc::vec::Vec`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r413_named`, proved: `error: no proof can be generated yet for a repeat of a constant whose type may own something; use `array::from_fn``
- `r414_field`, proved: `error: no proof can be generated yet for a const argument of more than 32 bits in a field, an impl's header, a closure or a static; make the type or the function generic in it`
- `r414_closure`, proved: `error: no proof can be generated yet for a const argument of more than 32 bits in a field, an impl's header, a closure or a static; make the type or the function generic in it`
- `r501_env`, plain: `error: the build gives no variable of this name, as with `--env``
- `r502_thread_local`, bare: `error: the codegen interfaces don't describe `std::thread::local_key::LocalKey`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r503_static_call`, bare: `error: the codegen interfaces don't describe `core::sync::atomic::plain::Atomic`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r503_table`, bare: `error: the codegen interfaces don't describe `generated_5515cc7a453fbe40`, so one is out of date, or a constant needs it and the crate's rule lacks `const_eval = True``
- `r601_feature`, plain: `error: unknown attribute`
- `r607_as_deref`, plain: `error: `&Name` doesn't implement `ToTarget<Target = &str>``
- `r608_borrow`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r608_held`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r608_own_trait`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r609_path`, plain: `error: a type parameter can't be `str`, a slice or a `dyn`, even with `?Sized`, so write that type in its place, or make the pointer the parameter`
- `r610_to_owned`, plain: `error: `{closure}` doesn't implement `FnOnce<(&str,), Output = String>``
- `r610_deref`, plain: `error: `{closure}` doesn't implement `FnOnce<(&String,), Output = &str>``
- `r611_field`, plain: `error: `char` doesn't implement `TryFrom<u8>``
