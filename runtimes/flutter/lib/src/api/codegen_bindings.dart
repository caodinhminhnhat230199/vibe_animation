/// Callbacks accepted by a generated Dart controller. Dart records match by
/// shape, so generated controllers can stay independent of Flutter.
typedef VbieControllerCodegenBindings = ({
  void Function(String name, bool value) setBool,
  bool? Function(String name) getBool,
  void Function(String name, double value) setNumber,
  double? Function(String name) getNumber,
  void Function(String name) fireTrigger,
  void Function(String name, String value) setText,
  String? Function(String name) getText,
  VbieViewModelCodegenBindings viewModel,
});

/// Callbacks that forward generated ViewModel operations to the controller.
typedef VbieViewModelCodegenBindings = ({
  void Function(String name, double value) setNumber,
  double? Function(String name) getNumber,
  void Function(String name, bool value) setBool,
  bool? Function(String name) getBool,
  void Function(String name, String value) setString,
  String? Function(String name) getString,
  void Function(String name, int argb) setColor,
  int? Function(String name) getColor,
  void Function(String name) fireTrigger,
});
