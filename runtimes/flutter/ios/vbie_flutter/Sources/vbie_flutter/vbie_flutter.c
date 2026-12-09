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

__attribute__((used)) static void *const vbie_keep[] = {
    (void *)vbie_file_load,
    (void *)vbie_file_free,
    (void *)vbie_instance_new,
    (void *)vbie_instance_free,
    (void *)vbie_advance,
    (void *)vbie_draw_list,
    (void *)vbie_invalidate_paths,
    (void *)vbie_error_message,
};
