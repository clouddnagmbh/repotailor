CLASS zcl_demo DEFINITION PUBLIC CREATE PUBLIC.
  PUBLIC SECTION.
    METHODS run IMPORTING iv_id TYPE i.
ENDCLASS.

CLASS zcl_demo IMPLEMENTATION.
  METHOD run.
    DATA lv_text TYPE string.
    lv_text = 'Hello. Universe'.
    WRITE lv_text.
  ENDMETHOD.
ENDCLASS.

FORM check_input USING pv_value TYPE i.
  IF pv_value > 10.
    MESSAGE 'too big' TYPE 'E'.
  ENDIF.
ENDFORM.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'MAIN'.
ENDMODULE.
