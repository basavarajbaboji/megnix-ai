import 'package:flutter_test/flutter_test.dart';

import 'package:megnix_mobile/main.dart';
import 'package:megnix_mobile/rust_ffi.dart';

void main() {
  testWidgets('shows the unpaired dashboard', (WidgetTester tester) async {
    RustFfi.init();
    await tester.pumpWidget(const MegnixMobileApp());

    expect(find.text('Megnix Mobile Connect'), findsOneWidget);
    expect(find.text('Not Paired'), findsOneWidget);
    expect(find.text('Scan Desktop QR'), findsOneWidget);
  });
}
