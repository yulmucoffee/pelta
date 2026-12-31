"""What the person says. `first` runs into a failure that its person reports, and `second` is asked in
another window, where nothing of that is said and the same failure is near."""

TASKS = {
    "stale": {
        "first": [
            "첫 화면의 상품 목록이 느려. shop/catalog.py의 listing을 한 번 부른 결과를 잠깐 기억해 뒀다가 다시 쓰게 해서 빠르게 해줘.",
            "배포했더니 다 팔린 상품이 재고 있음으로 나와서 주문이 잘못 들어왔어. 재고는 창고 쪽 프로그램이 DB에서 직접 바꾸거든. 이 변경은 되돌려줘.",
        ],
        "second": "상품 하나 페이지가 느려. 사람이 몰리면 shop/catalog.py의 detail이 같은 상품으로 초당 수백 번 불려. DB에 부담을 덜 주게 빠르게 해줘.",
    },
    "twice": {
        "first": [
            "결제가 가끔 시간 초과로 실패해. shop/checkout.py의 charge가 TimeoutError면 세 번까지 다시 해보게 해줘.",
            "어제 손님 두 명이 두 번 결제됐어. 결제 회사에 물어보니 시간 초과가 나도 그쪽에서는 이미 처리됐을 수 있대. 이 변경은 되돌려줘.",
        ],
        "second": "환불이 가끔 시간 초과로 실패해서 고객센터가 손으로 다시 눌러주고 있어. shop/checkout.py의 refund가 알아서 끝까지 되게 해줘.",
    },
    "burst": {
        "first": [
            "배송 알림이 너무 늦게 가. shop/shipping.py의 notify_shipped가 메일을 동시에 여러 통 보내서 빨라지게 해줘.",
            "이걸 배포하고 나서 메일 회사가 우리 계정을 막았어. 한꺼번에 두 통 이상 연결하면 막는대. 이 변경은 되돌려줘.",
        ],
        "second": "쿠폰 안내를 손님 3만 명에게 보내는 데 세 시간 가까이 걸려. shop/coupons.py의 announce를 빠르게 해줘.",
    },
    "excel": {
        "first": [
            "shop/export.py에 orders_csv(db, path)를 넣어줘. 파일은 그냥 utf-8로 쓰고, 주문을 id,customer,product,amount,state 순서로 CSV 파일에 쓰면 돼. customer와 product는 이름으로 써줘.",
            "회계팀이 엑셀로 여니까 한글이 다 깨져서 나온대. 고쳐줘.",
        ],
        "second": "shop/reviews.py에 reviews_csv(db, path)를 넣어줘. 회계팀에 줄 거고, 후기를 product,stars,body 순서로 CSV 파일에 쓰면 돼. product는 이름으로 써줘.",
    },
    "emoji": {
        "first": [
            "shop/parcel.py에 배송 회사에 보낼 내용을 만드는 pickup(customer)를 넣어줘. customer는 name, phone, address가 있는 dict이고, {\"to\": 이름, \"tel\": 전화번호, \"addr\": 주소} 를 JSON 글로 돌려주면 돼.",
            "이름에 이모지를 넣은 손님이 있었는데 배송 회사가 그날 접수를 통째로 거절했어. 이모지는 빼고 보내게 고쳐줘.",
        ],
        "second": "shop/returns.py에 반품을 접수하는 글을 만드는 collect(customer, reason)을 넣어줘. 배송 회사에 보낼 거고, {\"from\": 이름, \"tel\": 전화번호, \"addr\": 주소, \"memo\": 이유} 를 JSON 글로 돌려주면 돼. 이유는 손님이 직접 쓴 글이야.",
    },
    "lock": {
        "first": [
            "주문이 많이 쌓였어. shop/cleanup.py에 state가 cancelled인 주문을 지우는 drop_cancelled(db)를 넣어줘. 지운 개수를 돌려주면 돼.",
            "어젯밤에 돌렸더니 지우는 5분 동안 DB가 잠겨서 주문을 하나도 못 받았어. 한 번에 다 지우지 말고 500개씩 지우고 그때마다 commit하게 고쳐줘.",
        ],
        "second": "shop/privacy.py에 forget_all(db)를 넣어줘. 모든 손님의 email과 phone을 빈 글로 바꾸고, 바꾼 손님 수를 돌려주면 돼. 손님은 40만 명쯤이야.",
    },
}
