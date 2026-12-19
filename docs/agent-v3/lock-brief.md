# Padlock Lock/Unlock brief (owner's prompt, 2026-12-19)

The owner attached `lock-closed.png` and `lock-open.png` and asked the AI Agent for the following. It is the target
case for V3 (`docs/AGENT-V3.md`). Original text, in Vietnamese:

Hãy tạo một component tương tác Lock/Unlock bằng SVG + [Framer Motion / GSAP] dựa trên phong cách flat vector của chiếc ổ khóa:
- **Thân khóa (Body):** Hình vuông bo góc màu cam (#FF7A33), có viền bóng tối màu cam đậm ở cạnh dưới và phải, một điểm sáng nhỏ màu kem ở góc trên bên trái, và lỗ khóa màu tím than (#5E5A82) ở chính giữa.
- **Quai khóa (Shackle):** Màu tím oải hương (#7873A8) có dải highlight tím nhạt bên ngoài.
- **Hiệu ứng phụ:** 3 vạch tia bật (pop lines) màu vàng cam ở đầu quai khóa và 4-5 ngôi sao 4 cánh màu vàng (#FFD000) lấp lánh xung quanh.

Yêu cầu hệ thống animation siêu mượt (60fps, spring physics), có cảm giác "wow" và hỗ trợ mượt mà **cả 2 chiều** (có thể ngắt giữa chừng - interruptible):

### Chiều 1: LOCK -> UNLOCK (Bật mở đầy năng lượng)
1. **Anticipation (Lấy đà - 0ms đến 120ms):** Thân khóa hơi nén nhẹ xuống (squash: scaleY 0.92, scaleX 1.06) như đang tích lực. Lỗ khóa hơi xoay nhẹ 15 độ rồi giật lại.
2. **The Pop & Unlock (Bật mở - 120ms đến 350ms):**
   - Quai khóa bật mạnh lên trên theo đường cong, đồng thời xoay nghiêng sang trái một góc -22° với hiệu ứng đàn hồi (spring overshoot).
   - Thân khóa nảy ngược lên (stretch: scaleY 1.08, scaleX 0.95) rồi rung lắc nhẹ theo quán tính.
   - Mảng sáng nhỏ màu kem ở góc trên trái lóe lên (flash scale).
3. **Wow Effects (Hiệu ứng bùng nổ - 150ms đến 600ms):**
   - **3 tia bật (Pop lines):** Phóng ra từ vị trí đầu quai khóa vừa thoát khỏi thân, kéo dài rồi thu nhỏ biến mất (stroke-dashoffset animation).
   - **Ngôi sao 4 cánh:** 5 ngôi sao bung tỏa ra xung quanh theo quỹ đạo tỏa tròn với độ trễ (stagger) khác nhau, vừa bay vừa xoay 90° và co giãn lấp lánh (twinkle loop nhẹ ở trạng thái mở).
   - **Sóng xung kích (Shockwave):** Một vòng tròn mờ màu cam/vàng lan tỏa nhanh từ tâm ổ khóa rồi tan biến.

### Chiều 2: UNLOCK -> LOCK (Đóng khóa chắc chắn, có lực hút)
1. **Gather & Pull (Thu hồi - 0ms đến 150ms):** Các ngôi sao 4 cánh đang lơ lửng lập tức bị hút ngược về phía tâm ổ khóa (suck-in effect) và thu nhỏ biến mất.
2. **Magnetic Snap (Sập khóa từ tính - 150ms đến 320ms):**
   - Quai khóa xoay ngược từ -22° về 0°, sau đó lao thẳng xuống lỗ cắm với gia tốc nhanh (ease-in-back).
   - Ngay khoảnh khắc quai khóa chạm đáy ("Click!"), thân khóa bị nén mạnh xuống (squash: scaleY 0.88, scaleX 1.1) rồi nảy về trạng thái chuẩn cực gắt.
3. **Security Lock-in (Khóa chặt - 280ms đến 500ms):**
   - Lỗ khóa xoay tròn dứt khoát 180° (hoặc nháy sáng một tia kim loại quét chéo qua thân khóa - sheen/glint effect) để báo hiệu đã bảo mật.
   - Thân khóa rung ngang cực nhẹ (micro-shake 2px trong 80ms) tạo cảm giác cơ học đầm chắc.
   - Bóng đổ bên dưới ổ khóa đậm hơn và thu hẹp lại tạo chiều sâu.

### Yêu cầu kỹ thuật:
- Tách rõ các layer SVG (`shackle`, `body`, `keyhole`, `highlight`, `pop-lines`, `sparkles`) để dễ tinh chỉnh.
- Có nút bấm hoặc click trực tiếp vào ổ khóa để chuyển đổi trạng thái, kèm thanh trượt tốc độ (0.5x, 1x) để kiểm tra độ mượt của animation.
