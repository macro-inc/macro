"""Machine settings of the JS rules, set in .bazelrc.user (the bazelrc writer).

They are build settings, not --action_env, so they reach only the JS actions
that read them: an --action_env entry changes the key of every action that uses
the default shell environment, the Rust side's build scripts included.
"""

JsSettingInfo = provider(doc = "A JS build setting's value.", fields = ["value"])

def _js_string_flag_impl(ctx):
    return JsSettingInfo(value = ctx.build_setting_value)

js_string_flag = rule(
    implementation = _js_string_flag_impl,
    build_setting = config.string(flag = True),
    doc = "A string flag the JS rules read (bazel/js/BUILD.bazel).",
)
