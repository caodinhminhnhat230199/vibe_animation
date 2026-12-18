// Nothing in the app references vbie_* at link time: Dart finds them with
// dlsym via DynamicLibrary.process(). Referencing every exported function from
// this table makes the linker pull them in and keep them (the `used` attribute
// stops dead stripping of the table itself), so no -force_load is needed.
extern void vbie_file_load(void);
extern void vbie_file_free(void);
extern void vbie_instance_new(void);
extern void vbie_instance_free(void);
extern void vbie_advance(void);
extern void vbie_draw_list(void);
extern void vbie_invalidate_paths(void);
extern void vbie_error_message(void);
extern void vbie_set_bool(void);
extern void vbie_set_number(void);
extern void vbie_fire_trigger(void);
extern void vbie_get_bool(void);
extern void vbie_get_number(void);
extern void vbie_inputs(void);
extern void vbie_events(void);
extern void vbie_pointer(void);
extern void vbie_key(void);
extern void vbie_reset(void);
extern void vbie_set_text(void);
extern void vbie_get_text(void);
extern void vbie_vm_properties(void);
extern void vbie_vm_set_number(void);
extern void vbie_vm_get_number(void);
extern void vbie_vm_set_bool(void);
extern void vbie_vm_get_bool(void);
extern void vbie_vm_set_string(void);
extern void vbie_vm_get_string(void);
extern void vbie_vm_set_color(void);
extern void vbie_vm_get_color(void);
extern void vbie_vm_fire_trigger(void);

__attribute__((used)) static void *const vbie_keep[] = {
    (void *)vbie_file_load,
    (void *)vbie_file_free,
    (void *)vbie_instance_new,
    (void *)vbie_instance_free,
    (void *)vbie_advance,
    (void *)vbie_draw_list,
    (void *)vbie_invalidate_paths,
    (void *)vbie_error_message,
    (void *)vbie_set_bool,
    (void *)vbie_set_number,
    (void *)vbie_fire_trigger,
    (void *)vbie_get_bool,
    (void *)vbie_get_number,
    (void *)vbie_inputs,
    (void *)vbie_events,
    (void *)vbie_pointer,
    (void *)vbie_key,
    (void *)vbie_reset,
    (void *)vbie_set_text,
    (void *)vbie_get_text,
    (void *)vbie_vm_properties,
    (void *)vbie_vm_set_number,
    (void *)vbie_vm_get_number,
    (void *)vbie_vm_set_bool,
    (void *)vbie_vm_get_bool,
    (void *)vbie_vm_set_string,
    (void *)vbie_vm_get_string,
    (void *)vbie_vm_set_color,
    (void *)vbie_vm_get_color,
    (void *)vbie_vm_fire_trigger,
};
